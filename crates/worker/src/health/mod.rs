//! 부하기가 run 동안 초마다 자기 상태(처리 지연·CPU·메모리)를 재서 컨트롤러로 보낸다.
//! 판정은 하지 않는다 — 잰 값을 그대로 싣는다.

mod sys;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use handicap_engine::RunClock;
use handicap_proto::WORKER_HEALTH_MAX_SECONDS;
use handicap_proto::v1 as pb;
use pb::WorkerMessage;
use pb::worker_message::Payload;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tracing::warn;

use sys::{SysReader, SysReading, SysinfoReader};

pub(crate) const PROBE_SLEEP: Duration = Duration::from_millis(5);

/// 5ms 잠들기의 「늦게 깬 시간」을 모은다. 시각은 std::time::Instant.
pub(crate) struct DelayProbe {
    base: Instant,
    /// 끝난 잠들기 가운데 가장 늦게 깬 시간(µs).
    done_max_us: AtomicU64,
    /// 아직 안 깬 잠들기의 깨야 할 시각(base 기준 µs) + 1. 0 = 없음.
    pending_due_us: AtomicU64,
}

impl DelayProbe {
    pub(crate) fn new(base: Instant) -> Self {
        Self {
            base,
            done_max_us: AtomicU64::new(0),
            pending_due_us: AtomicU64::new(0),
        }
    }

    fn us_since_base(&self, t: Instant) -> u64 {
        u64::try_from(t.saturating_duration_since(self.base).as_micros()).unwrap_or(u64::MAX)
    }

    pub(crate) fn sleep_started(&self, due: Instant) {
        self.pending_due_us
            .store(self.us_since_base(due).saturating_add(1), Ordering::SeqCst);
    }

    /// 순서: ① woke − due(0 미만은 0)를 최대에 합친다 ② 그 뒤에 pending을 지운다.
    pub(crate) fn sleep_ended(&self, woke: Instant) {
        let marker = self.pending_due_us.load(Ordering::SeqCst);
        if marker != 0 {
            let late = self.us_since_base(woke).saturating_sub(marker - 1);
            self.done_max_us.fetch_max(late, Ordering::SeqCst);
        }
        self.pending_due_us.store(0, Ordering::SeqCst);
    }

    /// 끝난 잠들기의 최대(읽고 0으로)와, 아직 안 깬 잠들기가 `now`에 이미 늦은 시간 가운데 큰 쪽(µs).
    /// 순서: ① pending을 먼저 읽는다 ② 그 뒤에 끝난 최대를 읽고 0으로. (반대 순서면 초 경계에서
    /// 끝난 멈춤이 다음 초의 줄에만 나온다.)
    pub(crate) fn take(&self, now: Instant) -> u64 {
        let marker = self.pending_due_us.load(Ordering::SeqCst);
        let pending_late = if marker == 0 {
            0
        } else {
            self.us_since_base(now).saturating_sub(marker - 1)
        };
        let done = self.done_max_us.swap(0, Ordering::SeqCst);
        done.max(pending_late)
    }
}

/// 「같은 초 번호는 한 번만」: 줄의 초 = now_unix_s − 1. 앞서 낸 초(처음엔 시작 초 − 1)보다
/// 클 때만 Some.
pub(crate) struct SecondClock {
    last: Option<i64>,
}

impl SecondClock {
    /// 시작한 초(`start_unix_s`)보다 앞선 초의 줄은 내지 않는다 — 재기 시작 전에 끝난 초다.
    pub(crate) fn starting_at(start_unix_s: i64) -> Self {
        Self {
            last: Some(start_unix_s - 1),
        }
    }

    pub(crate) fn line_second(&mut self, now_unix_s: i64) -> Option<i64> {
        let ts = now_unix_s - 1;
        if self.last.is_none_or(|l| ts > l) {
            self.last = Some(ts);
            Some(ts)
        } else {
            None
        }
    }
}

/// 재는 스레드 → 보내기 작업으로 가는 것.
enum Reported {
    Host {
        cpu_count: u32,
        total_mem_bytes: u64,
    },
    Second(pb::WorkerHealthSecond),
}

pub(crate) struct HealthTask {
    stop: Option<std::sync::mpsc::Sender<()>>,
    probe: Option<JoinHandle<()>>,
    sender: Option<JoinHandle<()>>,
}

pub(crate) fn start(
    tx: mpsc::Sender<WorkerMessage>,
    run_id: String,
    worker_id: String,
    clock: RunClock,
) -> HealthTask {
    start_with(
        tx,
        run_id,
        worker_id,
        crate::resolve_hostname(),
        Box::new(|| Box::new(SysinfoReader::new())),
        clock,
    )
}

/// 읽는 쪽을 만드는 함수. 재는 스레드 안에서 부른다(첫 `refresh_*`가 런타임 스레드를 막지 않게).
type ReaderFactory = Box<dyn FnOnce() -> Box<dyn SysReader> + Send>;

pub(crate) fn start_with(
    tx: mpsc::Sender<WorkerMessage>,
    run_id: String,
    worker_id: String,
    hostname: String,
    make_reader: ReaderFactory,
    clock: RunClock,
) -> HealthTask {
    let probe = Arc::new(DelayProbe::new(Instant::now()));
    let probe_task = {
        let probe = probe.clone();
        tokio::spawn(async move {
            loop {
                let due = Instant::now() + PROBE_SLEEP;
                probe.sleep_started(due);
                tokio::time::sleep(PROBE_SLEEP).await;
                probe.sleep_ended(Instant::now());
            }
        })
    };

    let (stop_tx, stop_rx) = std::sync::mpsc::channel::<()>();
    let (line_tx, line_rx) = mpsc::unbounded_channel::<Reported>();
    let spawned = std::thread::Builder::new()
        .name("worker-health".into())
        .spawn(move || measure_loop(make_reader, probe, stop_rx, line_tx, clock));
    if let Err(e) = spawned {
        warn!(error = %e, "부하기 상태를 재는 스레드를 못 띄움 — 상태 없이 run을 진행");
    }

    let sender_task = tokio::spawn(send_health(line_rx, tx, run_id, worker_id, hostname));

    HealthTask {
        stop: Some(stop_tx),
        probe: Some(probe_task),
        sender: Some(sender_task),
    }
}

/// 모인 줄을 메시지로 묶어 보낸다. 메시지 하나는 `WORKER_HEALTH_MAX_SECONDS`줄까지 —
/// 넘치면 순서대로 나눠 보낸다(줄을 버리지 않는다).
async fn send_health(
    mut line_rx: mpsc::UnboundedReceiver<Reported>,
    tx: mpsc::Sender<WorkerMessage>,
    run_id: String,
    worker_id: String,
    hostname: String,
) {
    let mut cpu_count = 0u32;
    let mut total_mem_bytes = 0u64;
    while let Some(first) = line_rx.recv().await {
        let mut seconds = Vec::new();
        let mut absorb = |m: Reported| match m {
            Reported::Host {
                cpu_count: c,
                total_mem_bytes: t,
            } => {
                cpu_count = c;
                total_mem_bytes = t;
            }
            Reported::Second(s) => seconds.push(s),
        };
        absorb(first);
        while let Ok(more) = line_rx.try_recv() {
            absorb(more);
        }
        while !seconds.is_empty() {
            let rest = seconds.split_off(seconds.len().min(WORKER_HEALTH_MAX_SECONDS));
            let msg = WorkerMessage {
                payload: Some(Payload::Health(pb::WorkerHealth {
                    run_id: run_id.clone(),
                    worker_id: worker_id.clone(),
                    hostname: hostname.clone(),
                    cpu_count,
                    total_mem_bytes,
                    seconds,
                })),
            };
            seconds = rest;
            if tx.send(msg).await.is_err() {
                return;
            }
        }
    }
}

/// tokio 밖의 스레드: 초 경계마다 한 줄을 읽어 보낸다.
fn measure_loop(
    make_reader: ReaderFactory,
    probe: Arc<DelayProbe>,
    stop_rx: std::sync::mpsc::Receiver<()>,
    line_tx: mpsc::UnboundedSender<Reported>,
    clock: RunClock,
) {
    let mut seconds = SecondClock::starting_at(clock.now_s());
    let mut reader = make_reader();
    let (cpu_count, total_mem_bytes) = reader.host();
    if line_tx
        .send(Reported::Host {
            cpu_count,
            total_mem_bytes,
        })
        .is_err()
    {
        return;
    }
    loop {
        let now = clock.now();
        let until_boundary =
            Duration::from_secs(1) - Duration::from_nanos(u64::from(now.subsec_nanos()));
        if !matches!(
            stop_rx.recv_timeout(until_boundary),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        ) {
            return;
        }
        let now_s = clock.now_s();
        let Some(ts) = seconds.line_second(now_s) else {
            continue;
        };
        let delay = probe.take(Instant::now());
        let r: SysReading = reader.read();
        let line = pb::WorkerHealthSecond {
            ts_second: ts,
            delay_max_us: delay,
            proc_cpu_permille: r.proc_cpu_permille,
            sys_cpu_permille: r.sys_cpu_permille,
            proc_mem_bytes: r.proc_mem_bytes,
            used_mem_bytes: r.used_mem_bytes,
            swap_used_bytes: r.swap_used_bytes,
        };
        if line_tx.send(Reported::Second(line)).is_err() {
            return;
        }
    }
}

impl HealthTask {
    /// 남은 줄을 모두 보낸 뒤 돌아온다. 보내기가 2초 안에 안 끝나면(스트림이 꽉 참) 작업을
    /// 멈추고 끝까지 기다려, 그 작업이 쥔 `tx` 복사본이 스트림 닫기를 막지 않게 한다.
    pub(crate) async fn finish(mut self) {
        drop(self.stop.take());
        if let Some(p) = self.probe.take() {
            p.abort();
        }
        if let Some(mut s) = self.sender.take()
            && tokio::time::timeout(Duration::from_secs(2), &mut s)
                .await
                .is_err()
        {
            s.abort();
            let _ = s.await;
        }
    }

    #[cfg(test)]
    fn probe_abort_handle(&self) -> tokio::task::AbortHandle {
        self.probe.as_ref().expect("probe task").abort_handle()
    }
}

impl Drop for HealthTask {
    /// `finish`를 못 부르고 future가 통째로 버려지는 길에서도 5ms 탐침이 계속 돌지 않게 한다
    /// (tokio `JoinHandle`을 버려도 작업은 멈추지 않는다).
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(p) = self.probe.take() {
            p.abort();
        }
        if let Some(s) = self.sender.take() {
            s.abort();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use handicap_proto::v1 as pb;
    use pb::WorkerMessage;
    use pb::worker_message::Payload;
    use tokio::sync::mpsc::error::TryRecvError;

    struct NoneReader;
    impl SysReader for NoneReader {
        fn host(&mut self) -> (u32, u64) {
            (8, 17_179_869_184)
        }
        fn read(&mut self) -> SysReading {
            SysReading::default()
        }
    }

    fn health_of(m: WorkerMessage) -> pb::WorkerHealth {
        match m.payload {
            Some(Payload::Health(h)) => h,
            other => panic!("expected Health, got {other:?}"),
        }
    }

    fn start_fake(tx: mpsc::Sender<WorkerMessage>) -> HealthTask {
        start_with(
            tx,
            "run-1".into(),
            "w-1".into(),
            "host-x".into(),
            Box::new(|| Box::new(NoneReader)),
            RunClock::default(),
        )
    }

    #[test]
    fn probe_reports_finished_lateness_once() {
        let base = Instant::now();
        let p = DelayProbe::new(base);
        p.sleep_started(base + Duration::from_millis(5));
        p.sleep_ended(base + Duration::from_millis(12));
        assert_eq!(p.take(base + Duration::from_millis(12)), 7_000);
        assert_eq!(p.take(base + Duration::from_millis(12)), 0);
    }

    #[test]
    fn probe_reports_pending_lateness_while_still_asleep() {
        let base = Instant::now();
        let p = DelayProbe::new(base);
        p.sleep_started(base + Duration::from_millis(5));
        assert_eq!(p.take(base + Duration::from_millis(305)), 300_000);
        p.sleep_ended(base + Duration::from_millis(405));
        assert_eq!(p.take(base + Duration::from_millis(405)), 400_000);
    }

    #[test]
    fn probe_on_time_is_zero() {
        let base = Instant::now();
        let p = DelayProbe::new(base);
        p.sleep_started(base + Duration::from_millis(5));
        assert_eq!(p.take(base + Duration::from_millis(3)), 0);
    }

    #[test]
    fn second_clock_never_repeats_or_goes_back() {
        let mut c = SecondClock::starting_at(99);
        assert_eq!(c.line_second(100), Some(99));
        assert_eq!(c.line_second(100), None);
        assert_eq!(c.line_second(101), Some(100));
        assert_eq!(c.line_second(99), None);
        assert_eq!(c.line_second(105), Some(104));
    }

    #[test]
    fn second_clock_starting_at_never_emits_a_second_before_start() {
        let mut c = SecondClock::starting_at(100);
        assert_eq!(c.line_second(100), None);
        assert_eq!(c.line_second(101), Some(100));
        assert_eq!(c.line_second(101), None);
        assert_eq!(c.line_second(102), Some(101));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn lines_follow_run_clock() {
        let (tx, mut rx) = mpsc::channel::<WorkerMessage>(64);
        let wall_s = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let task = start_with(
            tx,
            "run-1".into(),
            "w-1".into(),
            "host-x".into(),
            Box::new(|| Box::new(NoneReader)),
            RunClock::new(0, Some(-5000)),
        );
        tokio::time::sleep(Duration::from_millis(2_300)).await;
        task.finish().await;
        let end_s = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let mut seconds = Vec::new();
        while let Ok(m) = rx.try_recv() {
            seconds.extend(health_of(m).seconds.iter().map(|l| l.ts_second));
        }
        assert!(!seconds.is_empty(), "줄이 와야 한다");
        // 줄은 run이 도는 동안 계속 찍히므로 시작~끝 벽시계 + 5초 범위 안이어야 한다(밀기가 없으면 이 범위 밖).
        for ts in seconds {
            assert!(
                (wall_s + 4..=end_s + 6).contains(&ts),
                "ts_second {ts}는 벽시계 {wall_s}..{end_s} + 5 근처여야 한다"
            );
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn unreadable_values_are_none_not_zero() {
        let (tx, mut rx) = mpsc::channel::<WorkerMessage>(64);
        let task = start_fake(tx);
        tokio::time::sleep(Duration::from_millis(2_300)).await;
        task.finish().await;
        let mut seconds = Vec::new();
        while let Ok(m) = rx.try_recv() {
            let h = health_of(m);
            assert_eq!(h.run_id, "run-1");
            assert_eq!(h.worker_id, "w-1");
            assert_eq!(h.hostname, "host-x");
            assert_eq!(h.cpu_count, 8);
            assert_eq!(h.total_mem_bytes, 17_179_869_184);
            seconds.extend(h.seconds);
        }
        assert!(!seconds.is_empty());
        for s in &seconds {
            assert_eq!(s.proc_cpu_permille, None);
            assert_eq!(s.sys_cpu_permille, None);
            assert_eq!(s.proc_mem_bytes, None);
            assert_eq!(s.used_mem_bytes, None);
            assert_eq!(s.swap_used_bytes, None);
        }
        assert!(seconds.windows(2).all(|w| w[0].ts_second < w[1].ts_second));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn finish_sends_everything_then_stops() {
        let (tx, mut rx) = mpsc::channel::<WorkerMessage>(64);
        let task = start_fake(tx.clone());
        tokio::time::sleep(Duration::from_millis(2_300)).await;
        task.finish().await;
        let mut lines = 0;
        while let Ok(m) = rx.try_recv() {
            lines += health_of(m).seconds.len();
        }
        assert!(lines >= 1, "finish 뒤에 받은 줄이 없다");
        tokio::time::sleep(Duration::from_millis(1_100)).await;
        assert!(matches!(
            rx.try_recv(),
            Err(TryRecvError::Empty | TryRecvError::Disconnected)
        ));
        drop(tx);
    }

    /// `read()`가 풀려날 때까지 멈추는 가짜. 들어갔다는 신호를 보내고, 풀어 주는 신호를 기다린다.
    struct BlockingReader {
        entered: std::sync::mpsc::Sender<()>,
        release: std::sync::mpsc::Receiver<()>,
        first: bool,
    }
    impl SysReader for BlockingReader {
        fn host(&mut self) -> (u32, u64) {
            (8, 17_179_869_184)
        }
        fn read(&mut self) -> SysReading {
            if !self.first {
                return SysReading::default();
            }
            self.first = false;
            let _ = self.entered.send(());
            let _ = self.release.recv();
            SysReading {
                swap_used_bytes: Some(4242),
                ..SysReading::default()
            }
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn finish_waits_for_the_line_in_flight() {
        let (tx, mut rx) = mpsc::channel::<WorkerMessage>(64);
        let (entered_tx, entered_rx) = std::sync::mpsc::channel::<()>();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let task = start_with(
            tx.clone(),
            "run-1".into(),
            "w-1".into(),
            "host-x".into(),
            Box::new(move || {
                Box::new(BlockingReader {
                    entered: entered_tx,
                    release: release_rx,
                    first: true,
                })
            }),
            RunClock::default(),
        );
        tokio::task::spawn_blocking(move || entered_rx.recv_timeout(Duration::from_secs(3)))
            .await
            .unwrap()
            .expect("read()에 들어가지 못했다");
        let finishing = tokio::spawn(task.finish());
        tokio::time::sleep(Duration::from_millis(50)).await;
        release_tx.send(()).unwrap();
        tokio::time::timeout(Duration::from_secs(2), finishing)
            .await
            .expect("finish가 2초 안에 돌아오지 않았다")
            .unwrap();
        let mut marked = 0;
        while let Ok(m) = rx.try_recv() {
            marked += health_of(m)
                .seconds
                .iter()
                .filter(|s| s.swap_used_bytes == Some(4242))
                .count();
        }
        assert_eq!(marked, 1, "재던 줄이 finish가 돌아온 뒤 채널에 있어야 한다");
        drop(tx);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn reader_is_built_off_the_caller_thread() {
        let (tx, _rx) = mpsc::channel::<WorkerMessage>(64);
        let (id_tx, id_rx) = std::sync::mpsc::channel();
        let task = start_with(
            tx,
            "run-1".into(),
            "w-1".into(),
            "host-x".into(),
            Box::new(move || {
                let cur = std::thread::current();
                assert_eq!(cur.name(), Some("worker-health"));
                let _ = id_tx.send(cur.id());
                Box::new(NoneReader)
            }),
            RunClock::default(),
        );
        let built_on =
            tokio::task::spawn_blocking(move || id_rx.recv_timeout(Duration::from_secs(3)))
                .await
                .unwrap()
                .expect("읽는 쪽을 만들지 않았다");
        assert_ne!(built_on, std::thread::current().id());
        task.finish().await;
    }

    fn second_at(ts: i64) -> Reported {
        Reported::Second(pb::WorkerHealthSecond {
            ts_second: ts,
            delay_max_us: 0,
            proc_cpu_permille: None,
            sys_cpu_permille: None,
            proc_mem_bytes: None,
            used_mem_bytes: None,
            swap_used_bytes: None,
        })
    }

    #[tokio::test]
    async fn backlog_over_the_cap_is_split_in_order() {
        let cap = handicap_proto::WORKER_HEALTH_MAX_SECONDS;
        let total = cap * 2 + 3;
        let (line_tx, line_rx) = mpsc::unbounded_channel::<Reported>();
        for i in 0..total {
            line_tx.send(second_at(i as i64)).unwrap();
        }
        drop(line_tx);
        let (tx, mut rx) = mpsc::channel::<WorkerMessage>(16);
        send_health(line_rx, tx, "run-1".into(), "w-1".into(), "host-x".into()).await;
        let mut sizes = Vec::new();
        let mut all = Vec::new();
        while let Ok(m) = rx.try_recv() {
            let h = health_of(m);
            sizes.push(h.seconds.len());
            all.extend(h.seconds.iter().map(|s| s.ts_second));
        }
        assert_eq!(sizes, vec![cap, cap, 3]);
        assert_eq!(all, (0..total as i64).collect::<Vec<_>>());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn drop_without_finish_stops_the_probe() {
        let (tx, _rx) = mpsc::channel::<WorkerMessage>(64);
        let task = start_fake(tx);
        let probe = task.probe_abort_handle();
        assert!(!probe.is_finished());
        drop(task);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(probe.is_finished());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn finish_times_out_on_full_stream_and_releases_it() {
        let (tx, mut rx) = mpsc::channel::<WorkerMessage>(1);
        let task = start_fake(tx.clone());
        tokio::time::sleep(Duration::from_millis(3_300)).await;
        let t0 = Instant::now();
        task.finish().await;
        assert!(
            t0.elapsed() < Duration::from_millis(2_500),
            "{:?}",
            t0.elapsed()
        );
        assert_eq!(rx.sender_strong_count(), 1);
        drop(tx);
        let r = tokio::time::timeout(Duration::from_secs(2), async {
            while rx.recv().await.is_some() {}
        })
        .await;
        assert!(r.is_ok());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn finish_returns_when_stream_closed() {
        let (tx, rx) = mpsc::channel::<WorkerMessage>(64);
        let task = start_fake(tx);
        drop(rx);
        tokio::time::sleep(Duration::from_millis(1_200)).await;
        let t0 = Instant::now();
        task.finish().await;
        assert!(
            t0.elapsed() < Duration::from_millis(2_500),
            "{:?}",
            t0.elapsed()
        );
    }
}
