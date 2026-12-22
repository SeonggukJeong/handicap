//! run이 도는 동안 Jennifer를 고정 간격으로 불러 응답 원문을 run 옆에 쌓는다(spec §6.3, R16–R28).
//!
//! 수집의 어떤 실패도 run 상태·판정·메트릭을 건드리지 않는다 — 이 모듈은 `run_jennifer`·
//! `run_jennifer_samples`만 쓰고, `runs`는 상태를 읽기만 한다.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

use super::client::{self, DomainInfo, JenniferClient};
use super::config::{Baselines, JenniferRunConfig, MAX_DOMAIN_IDS, POLL_SECONDS_RANGE, TargetMode};
use super::{
    NOTE_CONNECTION_CHANGED, NOTE_DOMAINS_CAPPED, NOTE_LIFETIME_CAP, NOTE_NEVER_POLLED,
    NOTE_NO_CONNECTION, NOTE_NO_DOMAIN_LIST, NOTE_STATUS_READ_FAILED,
};
use crate::store::runs::{self, RunStatus};
use crate::store::{self, Db, jennifer as js};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    pub interval: Duration,
    pub request_timeout: Duration,
    pub domain_list_timeout: Duration,
}

impl Timing {
    /// 차례 간격 = `poll_seconds`, 요청 제한 시간 = `poll_seconds − 1`(주기보다 늘 짧다), 목록 10초.
    /// 저장 범위(5–60) 밖의 값은 범위 끝으로 붙인다 — 간격 0은 `tokio::time::interval`이 받지 않는다.
    pub fn from_poll_seconds(poll_seconds: u32) -> Self {
        let p =
            u64::from(poll_seconds.clamp(*POLL_SECONDS_RANGE.start(), *POLL_SECONDS_RANGE.end()));
        Self {
            interval: Duration::from_secs(p),
            request_timeout: Duration::from_secs(p - 1),
            domain_list_timeout: client::DOMAIN_LIST_TIMEOUT,
        }
    }
}

/// 수집 작업의 수명 상한(R21): 예상 run 길이 + max(시작 유예, HTTP 제한 시간 + 15) + 뒷 유예 + 180초.
pub fn lifetime_cap(
    run_seconds: u64,
    http_timeout_seconds: u32,
    startup_grace_s: u64,
    backstop_grace_s: u64,
) -> Duration {
    let startup_s = startup_grace_s.max(u64::from(http_timeout_seconds) + 15);
    Duration::from_secs(run_seconds + startup_s + backstop_grace_s + 180)
}

pub struct StartArgs {
    pub db: Db,
    pub run_id: String,
    pub config: JenniferRunConfig,
    pub workers_local: bool,
    pub lifetime_cap: Duration,
}

/// `spawn_run`이 부른다. 작업을 띄우고 바로 돌아온다(DB를 읽지 않는다).
pub fn start(args: StartArgs) -> JoinHandle<()> {
    tokio::spawn(run_collector(args, None))
}

/// `snapshot_json` — 조각 B가 읽는 모양. 칸 순서가 곧 JSON 순서다. 토큰·주소는 넣지 않는다.
#[derive(Serialize)]
struct Snapshot<'a> {
    connection_id: i64,
    connection_name: &'a str,
    poll_seconds: u32,
    node_cores: Option<u32>,
    mode: TargetMode,
    domain_ids: &'a [i64],
    baselines: &'a Baselines,
    workers_local: bool,
}

/// `domains_json`의 한 항목.
#[derive(Serialize)]
struct DomainName<'a> {
    domain_id: i64,
    name: Option<&'a str>,
}

/// 시험이 짧은 간격을 넣는 본체. `timing_override`가 없으면 연결의 `poll_seconds`로 정한다.
pub async fn run_collector(args: StartArgs, timing_override: Option<Timing>) {
    let StartArgs {
        db,
        run_id,
        config,
        workers_local,
        lifetime_cap,
    } = args;
    let started = Instant::now();
    let started_ms = store::now_ms();
    let Some(target) = config.targets.into_iter().next() else {
        return;
    };
    let conn = match js::get_connection_by_id(&db, target.connection_id).await {
        Ok(c) => c,
        Err(_) => {
            tracing::warn!(run_id = %run_id, "jennifer connection read failed at start");
            return;
        }
    };
    let ready = conn.and_then(|c| {
        JenniferClient::new(&c.base_url, &c.token)
            .ok()
            .map(|client| (c, client))
    });
    let Some((conn, client)) = ready else {
        if js::insert_run(
            &db,
            &run_id,
            None,
            started_ms,
            Some(started_ms),
            Some(NOTE_NO_CONNECTION),
        )
        .await
        .is_err()
        {
            tracing::warn!(run_id = %run_id, "jennifer run record write failed");
        }
        remove_if_run_gone(&db, &run_id).await;
        return;
    };
    let timing = timing_override.unwrap_or_else(|| Timing::from_poll_seconds(conn.poll_seconds));
    let snapshot = serde_json::to_string(&Snapshot {
        connection_id: conn.id,
        connection_name: &conn.name,
        poll_seconds: conn.poll_seconds,
        node_cores: conn.node_cores,
        mode: target.mode,
        domain_ids: &target.domain_ids,
        baselines: &conn.baselines,
        workers_local,
    })
    .expect("스냅샷은 늘 JSON으로 바뀐다");
    if js::insert_run(&db, &run_id, Some(&snapshot), started_ms, None, None)
        .await
        .is_err()
    {
        tracing::warn!(run_id = %run_id, "jennifer run record write failed");
        return;
    }
    let domains = match target.mode {
        TargetMode::Selected => target.domain_ids,
        TargetMode::All => Vec::new(),
    };
    Collector {
        db,
        run_id: run_id.into(),
        connection_id: conn.id,
        base_url: conn.base_url,
        token: conn.token,
        client: Arc::new(client),
        mode: target.mode,
        timing,
        lifetime_cap,
        started,
        domains,
        capped: false,
        list: List::Wanted,
        in_flight: HashMap::new(),
        seq: 0,
        polled: false,
        ran_running: false,
    }
    .run()
    .await;
}

/// run 행이 없으면 그 run의 수집 기록(`run_jennifer` 행·표본)을 지우고 `true`.
/// 시나리오 삭제 연쇄가 이 작업의 쓰기보다 먼저 지나가면 그 뒤에 쓴 행은 연쇄가 지우지 못한다.
async fn remove_if_run_gone(db: &Db, run_id: &str) -> bool {
    if !matches!(runs::status_of(db, run_id).await, Ok(None)) {
        return false;
    }
    if js::delete_run_records(db, run_id).await.is_err() {
        tracing::warn!(run_id = %run_id, "jennifer orphan record delete failed");
    }
    true
}

enum List {
    /// 아직 못 받았고 요청도 없다 — Jennifer를 부르는 다음 차례에 띄운다.
    Wanted,
    Fetching(JoinHandle<Option<Vec<DomainInfo>>>),
    Received,
}

enum Stop {
    RunEnded,
    LifetimeCap,
    ConnectionChanged,
    StatusReadFailed,
}

enum Tick {
    Continue,
    Stop(Stop),
    /// run 행이 없어졌다(시나리오 삭제).
    RunGone,
}

struct Collector {
    db: Db,
    run_id: Arc<str>,
    connection_id: i64,
    base_url: String,
    token: String,
    client: Arc<JenniferClient>,
    mode: TargetMode,
    timing: Timing,
    lifetime_cap: Duration,
    started: Instant,
    /// 이번 차례에 부를 도메인. `all`은 목록을 받기 전까지 비어 있고, 목록의 앞 `MAX_DOMAIN_IDS`개까지만 든다.
    domains: Vec<i64>,
    /// `all`에서 받은 목록이 `MAX_DOMAIN_IDS`개를 넘어 뒤를 잘랐다.
    capped: bool,
    list: List,
    /// 도메인별 진행 중 요청(보낸 때부터 결과 행을 쓴 때까지, R24).
    in_flight: HashMap<i64, JoinHandle<()>>,
    /// `running` 차례 번호(0부터). `pending` 차례는 세지 않는다.
    seq: i64,
    /// `/api/realtime/instance`를 한 번이라도 불렀다.
    polled: bool,
    ran_running: bool,
}

impl Collector {
    async fn run(mut self) {
        let mut ticker = tokio::time::interval(self.timing.interval);
        ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let stop = loop {
            ticker.tick().await;
            match self.tick().await {
                Tick::Continue => {}
                Tick::Stop(stop) => break stop,
                Tick::RunGone => {
                    self.wait_requests().await;
                    if let List::Fetching(h) = std::mem::replace(&mut self.list, List::Wanted) {
                        let _ = h.await;
                    }
                    remove_if_run_gone(&self.db, &self.run_id).await;
                    return;
                }
            }
        };
        self.finish(stop).await;
    }

    async fn tick(&mut self) -> Tick {
        if self.started.elapsed() >= self.lifetime_cap {
            return Tick::Stop(Stop::LifetimeCap);
        }
        let status = match runs::status_of(&self.db, &self.run_id).await {
            Ok(Some(s)) => s,
            Ok(None) => return Tick::RunGone,
            Err(_) => return Tick::Stop(Stop::StatusReadFailed),
        };
        let run_ended = !matches!(status, RunStatus::Pending | RunStatus::Running);
        match js::get_connection_endpoint(&self.db, self.connection_id).await {
            Ok(Some(ep)) if ep.base_url == self.base_url => {
                if ep.token != self.token {
                    match JenniferClient::new(&ep.base_url, &ep.token) {
                        Ok(client) => {
                            self.client = Arc::new(client);
                            self.token = ep.token;
                        }
                        Err(_) => return Tick::Stop(Stop::ConnectionChanged),
                    }
                }
            }
            Ok(_) => return Tick::Stop(Stop::ConnectionChanged),
            Err(_) => {
                tracing::warn!(run_id = %self.run_id, "jennifer connection read failed");
                return if run_ended {
                    Tick::Stop(Stop::RunEnded)
                } else {
                    Tick::Continue
                };
            }
        }
        if status == RunStatus::Pending {
            return Tick::Continue;
        }
        if run_ended && !self.polled {
            return Tick::Stop(Stop::RunEnded);
        }
        if !run_ended {
            self.ran_running = true;
        }
        self.reap_list().await;
        self.spawn_list();
        self.poll_domains().await;
        if run_ended {
            Tick::Stop(Stop::RunEnded)
        } else {
            Tick::Continue
        }
    }

    fn spawn_list(&mut self) {
        if matches!(self.list, List::Wanted) {
            let client = self.client.clone();
            let timeout = self.timing.domain_list_timeout;
            self.list = List::Fetching(tokio::spawn(async move {
                client.list_domains(timeout).await.ok()
            }));
        }
    }

    async fn reap_list(&mut self) {
        if matches!(&self.list, List::Fetching(h) if h.is_finished())
            && let List::Fetching(h) = std::mem::replace(&mut self.list, List::Wanted)
        {
            self.take_list(h.await.ok().flatten()).await;
        }
    }

    /// 받은 목록으로 대상 도메인(`all`)과 `domains_json`을 정한다. `None`이면 다음 차례에 다시 부른다.
    async fn take_list(&mut self, got: Option<Vec<DomainInfo>>) {
        let Some(list) = got else {
            return;
        };
        self.list = List::Received;
        let names: HashMap<i64, &str> = list
            .iter()
            .map(|d| (d.domain_id, d.name.as_str()))
            .collect();
        if self.mode == TargetMode::All {
            let mut seen = HashSet::new();
            let mut ids = list
                .iter()
                .map(|d| d.domain_id)
                .filter(|id| seen.insert(*id));
            self.domains = ids.by_ref().take(MAX_DOMAIN_IDS).collect();
            self.capped = ids.next().is_some();
        }
        let entries: Vec<DomainName> = self
            .domains
            .iter()
            .map(|&domain_id| DomainName {
                domain_id,
                name: names.get(&domain_id).copied(),
            })
            .collect();
        let json = serde_json::to_string(&entries).expect("도메인 목록은 늘 JSON으로 바뀐다");
        if js::set_domains(&self.db, &self.run_id, &json)
            .await
            .is_err()
        {
            tracing::warn!(run_id = %self.run_id, "jennifer domains write failed");
        }
    }

    /// 이번 차례를 한 번 돈다: 도메인마다 요청 작업을 띄우고, 앞 요청이 진행 중인 도메인은 건너뛴다.
    async fn poll_domains(&mut self) {
        let seq = self.seq;
        self.seq += 1;
        let mut skipped = 0_i64;
        for &domain_id in &self.domains {
            if self
                .in_flight
                .get(&domain_id)
                .is_some_and(|h| !h.is_finished())
            {
                skipped += 1;
                continue;
            }
            let job = PollJob {
                db: self.db.clone(),
                run_id: self.run_id.clone(),
                connection_id: self.connection_id,
                domain_id,
                seq,
                client: self.client.clone(),
                timeout: self.timing.request_timeout,
            };
            self.in_flight.insert(domain_id, tokio::spawn(job.run()));
            self.polled = true;
        }
        if skipped > 0
            && js::add_skipped(&self.db, &self.run_id, skipped)
                .await
                .is_err()
        {
            tracing::warn!(run_id = %self.run_id, "jennifer skipped count write failed");
        }
    }

    async fn wait_requests(&mut self) {
        for (_, h) in self.in_flight.drain() {
            let _ = h.await;
        }
    }

    /// 진행 중이던 요청·목록 요청이 모두 끝난 뒤 사유와 `ended_ms`를 쓴다(R20).
    async fn finish(mut self, stop: Stop) {
        self.wait_requests().await;
        if let List::Fetching(h) = std::mem::replace(&mut self.list, List::Wanted) {
            self.take_list(h.await.ok().flatten()).await;
        }
        let note = match stop {
            Stop::LifetimeCap => Some(NOTE_LIFETIME_CAP),
            Stop::ConnectionChanged => Some(NOTE_CONNECTION_CHANGED),
            Stop::StatusReadFailed => Some(NOTE_STATUS_READ_FAILED),
            Stop::RunEnded if self.polled && self.capped => Some(NOTE_DOMAINS_CAPPED),
            Stop::RunEnded if self.polled => None,
            Stop::RunEnded
                if self.mode == TargetMode::All
                    && self.ran_running
                    && !matches!(self.list, List::Received) =>
            {
                Some(NOTE_NO_DOMAIN_LIST)
            }
            Stop::RunEnded => Some(NOTE_NEVER_POLLED),
        };
        if let Some(note) = note
            && js::set_note(&self.db, &self.run_id, note).await.is_err()
        {
            tracing::warn!(run_id = %self.run_id, "jennifer note write failed");
        }
        if js::finish_run(&self.db, &self.run_id, store::now_ms())
            .await
            .is_err()
        {
            tracing::warn!(run_id = %self.run_id, "jennifer run end write failed");
        }
        remove_if_run_gone(&self.db, &self.run_id).await;
    }
}

/// 도메인 하나에 대한 요청 한 번: `fetch_instances` → gzip → 표본 행.
struct PollJob {
    db: Db,
    run_id: Arc<str>,
    connection_id: i64,
    domain_id: i64,
    seq: i64,
    client: Arc<JenniferClient>,
    timeout: Duration,
}

impl PollJob {
    async fn run(self) {
        let sent_ms = store::now_ms();
        let result = self
            .client
            .fetch_instances(self.domain_id, self.timeout)
            .await;
        let recv_ms = store::now_ms();
        let (error_kind, http_status, body_gz) = match result {
            // 본문은 8 MiB까지 올 수 있어 압축을 블로킹 스레드에서 한다(비동기 실행기를 붙잡지 않게).
            Ok(client::Fetched { status, body }) => {
                match tokio::task::spawn_blocking(move || client::gzip(&body)).await {
                    Ok(gz) => (None, Some(status), Some(gz)),
                    Err(_) => {
                        tracing::warn!(
                            run_id = %self.run_id,
                            domain_id = self.domain_id,
                            seq = self.seq,
                            "jennifer sample compress failed"
                        );
                        return;
                    }
                }
            }
            Err(e) => (Some(e.kind.as_str()), e.http_status(), None),
        };
        let row = js::SampleInsert {
            run_id: &self.run_id,
            connection_id: self.connection_id,
            domain_id: self.domain_id,
            seq: self.seq,
            sent_ms,
            recv_ms,
            ok: body_gz.is_some(),
            error_kind,
            http_status,
            body_gz: body_gz.as_deref(),
        };
        if js::insert_sample(&self.db, &row).await.is_err() {
            tracing::warn!(
                run_id = %self.run_id,
                domain_id = self.domain_id,
                seq = self.seq,
                "jennifer sample insert failed"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lifetime_cap_formula() {
        // 60 + max(90, 30 + 15) + 120 + 180 = 450
        assert_eq!(lifetime_cap(60, 30, 90, 120), Duration::from_secs(450));
        // 60 + max(90, 100 + 15) + 120 + 180 = 475
        assert_eq!(lifetime_cap(60, 100, 90, 120), Duration::from_secs(475));
    }

    /// 요청별 목표 run: 구간 60초 × 반복 3 = 180초.
    #[test]
    fn lifetime_cap_covers_every_repeat_of_a_request_mix() {
        let profile = handicap_proto::v1::Profile {
            request_mix: Some(handicap_proto::v1::RequestMix {
                segments: vec![handicap_proto::v1::FlowSegment {
                    duration_seconds: 60,
                    start: vec![1.0],
                    end: vec![1.0],
                }],
                repeat: 3,
                owner_weights: vec![],
                owner_index: 0,
            }),
            ..Default::default()
        };
        let run_seconds = handicap_proto::run_duration_secs(&profile);
        // 180 + 90 + 120 + 180 = 570
        assert_eq!(
            lifetime_cap(run_seconds, 30, 90, 120),
            Duration::from_secs(570)
        );
    }

    #[test]
    fn timing_from_poll_seconds() {
        assert_eq!(
            Timing::from_poll_seconds(5),
            Timing {
                interval: Duration::from_secs(5),
                request_timeout: Duration::from_secs(4),
                domain_list_timeout: Duration::from_secs(10),
            }
        );
        assert_eq!(
            Timing::from_poll_seconds(60),
            Timing {
                interval: Duration::from_secs(60),
                request_timeout: Duration::from_secs(59),
                domain_list_timeout: Duration::from_secs(10),
            }
        );
    }

    #[test]
    fn collector_snapshot_reads_back() {
        use crate::jennifer::config::Baseline;
        use crate::jennifer::read::StoredSnapshot;
        let mut baselines = Baselines::new();
        baselines.insert(
            10000,
            Baseline {
                mem_request_mb: Some(2048),
                cpu_limit_m: Some(500),
                ..Baseline::default()
            },
        );
        let json = serde_json::to_string(&Snapshot {
            connection_id: 7,
            connection_name: "Jennifer",
            poll_seconds: 5,
            node_cores: Some(8),
            mode: TargetMode::Selected,
            domain_ids: &[10000, 10001],
            baselines: &baselines,
            workers_local: false,
        })
        .unwrap();
        let read: StoredSnapshot = serde_json::from_str(&json).unwrap();
        assert_eq!(
            read,
            StoredSnapshot {
                connection_id: 7,
                connection_name: "Jennifer".into(),
                poll_seconds: 5,
                node_cores: Some(8),
                mode: TargetMode::Selected,
                baselines,
                workers_local: false,
            }
        );
    }

    #[test]
    fn timing_out_of_range_is_clamped() {
        assert_eq!(Timing::from_poll_seconds(0), Timing::from_poll_seconds(5));
        assert_eq!(
            Timing::from_poll_seconds(600),
            Timing::from_poll_seconds(60)
        );
    }
}
