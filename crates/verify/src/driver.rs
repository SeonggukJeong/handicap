use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, anyhow};
use serde_json::{Value, json};

use crate::cases::{CaseSpec, Suite, scenario_yaml, suite};
use crate::compare::{CaseOutcome, compare_case};
use crate::record::{CaseLog, Ending};
use crate::server::TruthServer;
use crate::tolerance::Tolerances;

pub const MIN_VERSION: (u64, u64, u64) = (0, 17, 0);

const SETTLE_SLEEP: Duration = Duration::from_millis(500);
const SETTLE_WITHIN: Duration = Duration::from_secs(5);
const POLL_EVERY: Duration = Duration::from_millis(250);
const HEALTH_LIMIT: Duration = Duration::from_secs(30);
const RUN_EXTRA_SECS: u64 = 120;

pub struct Target {
    pub base: String,
    pub version: String,
    pub attached: bool,
    child: Option<std::process::Child>,
    dir: Option<PathBuf>,
}

impl Drop for Target {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(dir) = self.dir.take() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// REST 오류를 글자로. 이 글이 「실행 실패」 사유로 보고서에 들어가므로 주소를 뺀다.
pub fn rest_error_text(e: reqwest::Error) -> String {
    e.without_url().to_string()
}

pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let core = s.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .expect("reqwest client")
}

async fn get_json(c: &reqwest::Client, url: &str) -> Result<Value, String> {
    let resp = c.get(url).send().await.map_err(rest_error_text)?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("HTTP {}", status.as_u16()));
    }
    resp.json::<Value>().await.map_err(rest_error_text)
}

async fn post_json(c: &reqwest::Client, url: &str, body: &Value) -> Result<Value, String> {
    let resp = c
        .post(url)
        .json(body)
        .send()
        .await
        .map_err(rest_error_text)?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("HTTP {}", status.as_u16()));
    }
    resp.json::<Value>().await.map_err(rest_error_text)
}

async fn read_version(base: &str) -> anyhow::Result<String> {
    let v = get_json(&client(), &format!("{base}/api/version"))
        .await
        .map_err(|e| anyhow!("버전을 읽지 못함: {e}"))?;
    let version = v
        .get("version")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("버전 응답에 version이 없음"))?
        .to_string();
    let parsed =
        parse_version(&version).ok_or_else(|| anyhow!("알 수 없는 버전 글자: {version}"))?;
    if parsed < MIN_VERSION {
        return Err(anyhow!(
            "Handicap {version}은 지원하지 않음 (최소 {}.{}.{})",
            MIN_VERSION.0,
            MIN_VERSION.1,
            MIN_VERSION.2
        ));
    }
    Ok(version)
}

fn log_tail(path: &Path) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(20)..].join("\n")
}

impl Target {
    pub async fn spawn(controller: &Path, worker: &Path) -> anyhow::Result<Target> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir =
            std::env::temp_dir().join(format!("handicap-verify-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).context("임시 폴더를 만들지 못함")?;
        let mut target = Target {
            base: String::new(),
            version: String::new(),
            attached: false,
            child: None,
            dir: Some(dir.clone()),
        };

        let l1 = std::net::TcpListener::bind("127.0.0.1:0")?;
        let l2 = std::net::TcpListener::bind("127.0.0.1:0")?;
        let rest_port = l1.local_addr()?.port();
        let grpc_port = l2.local_addr()?.port();
        drop((l1, l2));

        let log_path = dir.join("controller.log");
        let log = std::fs::File::create(&log_path)?;
        let child = std::process::Command::new(controller)
            .arg("--db")
            .arg(dir.join("verify.db"))
            .arg("--rest")
            .arg(format!("127.0.0.1:{rest_port}"))
            .arg("--grpc")
            .arg(format!("127.0.0.1:{grpc_port}"))
            .arg("--worker-bin")
            .arg(worker)
            .args(["--worker-mode", "subprocess"])
            .stdout(log.try_clone()?)
            .stderr(log)
            .spawn()
            .context("컨트롤러를 띄우지 못함")?;
        target.child = Some(child);
        target.base = format!("http://127.0.0.1:{rest_port}");

        let c = client();
        let deadline = Instant::now() + HEALTH_LIMIT;
        loop {
            if let Ok(r) = c.get(format!("{}/api/health", target.base)).send().await
                && r.status().is_success()
            {
                break;
            }
            let exited = target
                .child
                .as_mut()
                .and_then(|ch| ch.try_wait().ok().flatten());
            if exited.is_some() || Instant::now() >= deadline {
                return Err(anyhow!(
                    "컨트롤러가 뜨지 않음. 로그 끝 20줄:\n{}",
                    log_tail(&log_path)
                ));
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        target.version = read_version(&target.base).await?;
        Ok(target)
    }

    pub async fn attach(base_url: &str) -> anyhow::Result<Target> {
        let base = base_url.trim_end_matches('/').to_string();
        let version = read_version(&base).await?;
        Ok(Target {
            base,
            version,
            attached: true,
            child: None,
            dir: None,
        })
    }
}

#[derive(Debug)]
pub enum WaitOutcome {
    /// `completed`·`failed`·`aborted` 가운데 하나.
    Terminal(String),
    LimitExceeded,
    RestError(String),
}

pub async fn wait_run(base: &str, id: &str, limit: Duration) -> WaitOutcome {
    let c = client();
    let deadline = Instant::now() + limit;
    loop {
        match get_json(&c, &format!("{base}/api/runs/{id}")).await {
            Err(e) => return WaitOutcome::RestError(e),
            Ok(v) => {
                if let Some(s) = v.get("status").and_then(Value::as_str)
                    && matches!(s, "completed" | "failed" | "aborted")
                {
                    return WaitOutcome::Terminal(s.to_string());
                }
            }
        }
        if Instant::now() >= deadline {
            return WaitOutcome::LimitExceeded;
        }
        tokio::time::sleep(POLL_EVERY).await;
    }
}

pub struct CaseResult {
    pub id: &'static str,
    pub title: &'static str,
    pub condition: String,
    /// 붙기 방식만 Some.
    pub run_id: Option<String>,
    pub new_conn_requests: u64,
    /// `[Responded, ClosedBeforeResponse, ClosedDuringBody, OutOfProtocol]` 순서.
    pub endings: [u64; 4],
    pub outcome: CaseOutcome,
    pub log: Option<CaseLog>,
    pub reports: BTreeMap<String, Value>,
}

pub struct SuiteResult {
    pub version: String,
    pub started_utc: String,
    pub os: &'static str,
    pub cores: usize,
    pub elapsed_secs: u64,
    pub tolerances_measured_here: bool,
    pub cases: Vec<CaseResult>,
}

struct Executed {
    run_id: String,
    log: CaseLog,
    reports: BTreeMap<String, Value>,
}

/// 실패하면 (run id, 사유).
async fn execute(
    c: &reqwest::Client,
    target: &Target,
    server: &TruthServer,
    spec: &CaseSpec,
    stamp: &str,
) -> Result<Executed, (Option<String>, String)> {
    let fail = |run: Option<&String>, m: String| (run.cloned(), m);
    server.register(spec.id, spec.behavior.clone());
    let yaml = scenario_yaml(spec, server.addr(), stamp);
    let sc = post_json(
        c,
        &format!("{}/api/scenarios", target.base),
        &json!({ "yaml": yaml }),
    )
    .await
    .map_err(|e| fail(None, format!("시나리오 생성 실패: {e}")))?;
    let scenario_id = sc
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| fail(None, "시나리오 응답에 id가 없음".to_string()))?;
    let run = post_json(
        c,
        &format!("{}/api/runs", target.base),
        &json!({ "scenario_id": scenario_id, "profile": spec.profile, "env": {} }),
    )
    .await
    .map_err(|e| fail(None, format!("run 생성 실패: {e}")))?;
    let run_id = run
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| fail(None, "run 응답에 id가 없음".to_string()))?
        .to_string();

    let limit = Duration::from_secs(spec.duration_secs + RUN_EXTRA_SECS);
    match wait_run(&target.base, &run_id, limit).await {
        WaitOutcome::Terminal(s) if s == "completed" => {}
        WaitOutcome::Terminal(s) => {
            if let Ok(v) = get_json(c, &format!("{}/api/runs/{run_id}", target.base)).await {
                eprintln!(
                    "[{}] run이 {s}로 끝남: {}",
                    spec.id,
                    v.get("message").and_then(Value::as_str).unwrap_or("")
                );
            }
            return Err(fail(Some(&run_id), format!("run이 {s}로 끝남")));
        }
        WaitOutcome::LimitExceeded => {
            return Err(fail(Some(&run_id), "run이 끝나지 않음".to_string()));
        }
        WaitOutcome::RestError(e) => {
            return Err(fail(Some(&run_id), format!("run 상태를 읽지 못함: {e}")));
        }
    }

    tokio::time::sleep(SETTLE_SLEEP).await;
    let settled = server.take_settled(spec.id, SETTLE_WITHIN).await;
    if settled.unsettled > 0 {
        return Err(fail(
            Some(&run_id),
            "정답 서버 기록이 정착하지 않음".to_string(),
        ));
    }

    let mut reports = BTreeMap::new();
    for &name in spec.samples {
        let url = if name.is_empty() {
            format!("{}/api/runs/{run_id}/report", target.base)
        } else {
            format!("{}/api/runs/{run_id}/report?sample={name}", target.base)
        };
        let r = get_json(c, &url)
            .await
            .map_err(|e| fail(Some(&run_id), format!("리포트를 읽지 못함: {e}")))?;
        reports.insert(name.to_string(), r);
    }
    Ok(Executed {
        run_id,
        log: settled.log,
        reports,
    })
}

pub async fn run_suite(
    target: &Target,
    kind: Suite,
    keep_records: bool,
) -> anyhow::Result<SuiteResult> {
    let started = Instant::now();
    let stamp = chrono::Utc::now()
        .format("%Y-%m-%d %H:%M:%S UTC")
        .to_string();
    let os = std::env::consts::OS;
    let tol = Tolerances::for_os(os, kind);
    let server = TruthServer::start()
        .await
        .context("정답 서버를 띄우지 못함")?;
    let c = client();
    let mut cases = Vec::new();
    for spec in suite(kind) {
        let result = execute(&c, target, &server, &spec, &stamp).await;
        let (run_id, log, reports, outcome) = match result {
            Ok(e) => {
                let outcome = compare_case(&spec, &e.log, &e.reports, &tol);
                (Some(e.run_id), e.log, e.reports, outcome)
            }
            Err((run, m)) => (
                run,
                CaseLog::default(),
                BTreeMap::new(),
                CaseOutcome::ExecFailed(m),
            ),
        };
        let count = |e: Ending| log.records.iter().filter(|r| r.ending == e).count() as u64;
        let endings = [
            count(Ending::Responded),
            count(Ending::ClosedBeforeResponse),
            count(Ending::ClosedDuringBody),
            count(Ending::OutOfProtocol),
        ];
        let new_conn_requests = log.records.iter().filter(|r| r.first_on_conn).count() as u64;
        cases.push(CaseResult {
            id: spec.id,
            title: spec.title,
            condition: spec.condition.clone(),
            run_id: if target.attached { run_id } else { None },
            new_conn_requests,
            endings,
            outcome,
            log: keep_records.then_some(log),
            reports: if keep_records {
                reports
            } else {
                BTreeMap::new()
            },
        });
    }
    Ok(SuiteResult {
        version: target.version.clone(),
        started_utc: stamp,
        os,
        cores: std::thread::available_parallelism().map_or(1, |n| n.get()),
        elapsed_secs: started.elapsed().as_secs(),
        tolerances_measured_here: tol.measured_here(),
        cases,
    })
}
