//! 요청별 목표 미리보기 — 저장도 전송도 하지 않는다. 검사 글은 run 생성과 같은 코드에서 나온다.

use axum::Json;
use axum::extract::{Path, State};
use handicap_engine::request_mix::{
    Counts, MixPlan, PointPlan, Problem, Reason, RequestMix, StepCounts, plan, step_counts,
};
use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;

use crate::app::AppState;
use crate::error::ApiError;
use crate::request_mix::{compute, parse_scenario};
use crate::store::scenarios;

/// 미리보기 계산의 동시 수. run 생성·예약의 계산은 여기에 들지 않는다.
static PREVIEWS: Semaphore = Semaphore::const_new(2);

/// 자리를 얻은 뒤에 `read`로 입력을 읽고 `compute`를 돌린다. 허가는 계산 클로저가 쥐므로 요청이
/// 버려져도 계산이 끝날 때 풀리고, 계산 전에 버려지면 허가도 함께 풀리고 계산은 시작하지 않는다.
async fn limited<I: Send + 'static, T: Send + 'static>(
    sem: &'static Semaphore,
    read: impl Future<Output = Result<I, ApiError>>,
    work: impl FnOnce(I) -> Result<T, String> + Send + 'static,
) -> Result<T, ApiError> {
    let permit = sem.acquire().await.map_err(anyhow::Error::from)?;
    let input = read.await?;
    compute(move || {
        let _permit = permit;
        work(input)
    })
    .await
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewRequest {
    #[serde(default)]
    pub request_mix: Option<RequestMix>,
}

#[derive(Debug, Serialize)]
pub struct PreviewResponse {
    flows: Vec<FlowOut>,
    needs_start_row: bool,
    steps: Vec<StepOut>,
    #[serde(skip_serializing_if = "Option::is_none")]
    plan: Option<PlanOut>,
}

#[derive(Debug, Serialize)]
struct FlowOut {
    name: Option<String>,
    needs_flow_row: bool,
}

/// `counts`와 `uncounted` 가운데 하나만 있다.
#[derive(Debug, Serialize)]
struct StepOut {
    id: String,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    counts: Option<Vec<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    uncounted: Option<&'static str>,
}

#[derive(Debug, Serialize)]
struct PlanOut {
    points: Vec<PointOut>,
    peak_starts: f64,
    total_seconds: u64,
    expected_requests: Vec<f64>,
}

#[derive(Debug, Serialize)]
struct PointOut {
    name: String,
    at_seconds: u32,
    targets: Vec<f64>,
    actual: Vec<f64>,
    starts: Vec<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    problem: Option<ProblemOut>,
}

#[derive(Debug, Serialize)]
struct ProblemOut {
    reasons: Vec<ReasonOut>,
    fixed: FixedOut,
}

/// 번호는 줄 번호(0부터).
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum ReasonOut {
    Pair {
        row: usize,
        needs: usize,
        per: [u32; 2],
        short: f64,
    },
    Tied {
        short: Vec<usize>,
        more: Vec<usize>,
    },
}

#[derive(Debug, Serialize)]
struct FixedOut {
    values: Vec<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total_rps: Option<f64>,
}

pub async fn preview(
    State(state): State<AppState>,
    Path(scenario_id): Path<String>,
    Json(body): Json<PreviewRequest>,
) -> Result<Json<PreviewResponse>, ApiError> {
    let read = async {
        scenarios::get(&state.db, &scenario_id)
            .await?
            .ok_or(ApiError::NotFound)
    };
    limited(&PREVIEWS, read, move |row| {
        let scenario = parse_scenario(&row.yaml)?;
        let plan = body
            .request_mix
            .map(|mix| plan(&scenario, &mix))
            .transpose()?;
        Ok(response(step_counts(&scenario), plan))
    })
    .await
    .map(Json)
}

fn response(counts: StepCounts, plan: Option<MixPlan>) -> PreviewResponse {
    PreviewResponse {
        flows: counts
            .flows
            .into_iter()
            .map(|f| FlowOut {
                name: f.name,
                needs_flow_row: f.needs_flow_row,
            })
            .collect(),
        needs_start_row: counts.needs_start_row,
        steps: counts
            .steps
            .into_iter()
            .map(|s| {
                let (counts, uncounted) = match s.counts {
                    Counts::PerFlow(counts) => (Some(counts), None),
                    Counts::Conditional => (None, Some("conditional")),
                    Counts::Never => (None, Some("never")),
                };
                StepOut {
                    id: s.id,
                    name: s.name,
                    counts,
                    uncounted,
                }
            })
            .collect(),
        plan: plan.map(plan_out),
    }
}

fn plan_out(plan: MixPlan) -> PlanOut {
    let expected_requests = plan.expected_requests();
    PlanOut {
        points: plan.points.into_iter().map(point_out).collect(),
        peak_starts: plan.peak_starts,
        total_seconds: plan.total_seconds,
        expected_requests,
    }
}

fn point_out(point: PointPlan) -> PointOut {
    PointOut {
        name: point.name,
        at_seconds: point.at_seconds,
        targets: point.targets,
        actual: point.actual,
        starts: point.starts,
        problem: point.problem.map(problem_out),
    }
}

fn problem_out(problem: Problem) -> ProblemOut {
    ProblemOut {
        reasons: problem
            .reasons
            .into_iter()
            .map(|r| match r {
                Reason::Pair {
                    row,
                    needs,
                    per,
                    short,
                } => ReasonOut::Pair {
                    row,
                    needs,
                    per,
                    short,
                },
                Reason::Tied { short, more } => ReasonOut::Tied { short, more },
            })
            .collect(),
        fixed: FixedOut {
            values: problem.fixed.values,
            total_rps: problem.fixed.total_rps,
        },
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
    use tokio::task::JoinHandle;

    use super::*;

    fn two_seats() -> &'static Semaphore {
        Box::leak(Box::new(Semaphore::new(2)))
    }

    /// 시작하면 `started`에 번호를 보내고, 돌려받은 송신자에 값을 넣거나 버릴 때까지 막히는 일.
    fn blocked(
        sem: &'static Semaphore,
        i: u8,
        started: &UnboundedSender<u8>,
    ) -> (mpsc::Sender<()>, JoinHandle<()>) {
        let (release, wait) = mpsc::channel::<()>();
        let started = started.clone();
        let task = tokio::spawn(async move {
            limited(sem, async { Ok(()) }, move |()| {
                started.send(i).ok();
                wait.recv().ok();
                Ok(())
            })
            .await
            .ok();
        });
        (release, task)
    }

    async fn next(rx: &mut UnboundedReceiver<u8>) -> u8 {
        tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .expect("일이 시작하지 않음")
            .expect("채널")
    }

    async fn assert_none_starts(rx: &mut UnboundedReceiver<u8>) {
        let got = tokio::time::timeout(Duration::from_millis(200), rx.recv()).await;
        assert!(got.is_err(), "시작하면 안 되는 일이 시작함: {got:?}");
    }

    #[tokio::test]
    async fn previews_run_two_at_a_time() {
        let sem = two_seats();
        let (tx, mut rx) = unbounded_channel();
        let jobs: Vec<_> = (0..3).map(|i| blocked(sem, i, &tx)).collect();
        let mut first = [next(&mut rx).await, next(&mut rx).await];
        first.sort_unstable();
        assert_eq!(first, [0, 1]);
        assert_none_starts(&mut rx).await;

        jobs[0].0.send(()).unwrap();
        assert_eq!(next(&mut rx).await, 2);
    }

    /// 없는 시나리오는 DB를 읽어야 404가 된다 — 자리가 없는 동안 답하지 않으면 아직 읽지 않은 것이다.
    #[tokio::test]
    async fn waiting_preview_has_not_read_the_scenario() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = AppState {
            db: db.clone(),
            coord: crate::grpc::coordinator::CoordinatorState::new(db),
            dispatcher: std::sync::Arc::new(crate::dispatcher::NoopDispatcher),
            ui_dir: None,
            settings: crate::settings::SettingsState::seeded_for_test(),
            scheduler_tz: chrono_tz::UTC,
            monitor: crate::monitor::MonitorSupervisor::default(),
        };
        let seats = PREVIEWS.acquire_many(2).await.unwrap();
        let mut asked = tokio::spawn(preview(
            State(state),
            Path("없는 시나리오".to_owned()),
            Json(PreviewRequest { request_mix: None }),
        ));
        let early = tokio::time::timeout(Duration::from_millis(200), &mut asked).await;
        assert!(early.is_err(), "자리를 얻기 전에 답함: {early:?}");

        drop(seats);
        let answer = tokio::time::timeout(Duration::from_secs(5), asked)
            .await
            .expect("자리가 났는데 답하지 않음")
            .unwrap();
        assert!(matches!(answer, Err(ApiError::NotFound)), "{answer:?}");
    }

    #[tokio::test]
    async fn dropped_request_keeps_its_place_until_done() {
        let sem = two_seats();
        let (tx, mut rx) = unbounded_channel();
        let (release_a, a) = blocked(sem, 0, &tx);
        let (_release_b, _b) = blocked(sem, 1, &tx);
        next(&mut rx).await;
        next(&mut rx).await;

        // 기다리던 것을 버리면 그 일은 시작하지 않는다.
        let (_release_c, c) = blocked(sem, 2, &tx);
        assert_none_starts(&mut rx).await;
        c.abort();
        assert!(c.await.unwrap_err().is_cancelled());

        // 도는 것을 버려도 계산이 끝날 때까지 자리는 비지 않는다.
        a.abort();
        assert!(a.await.unwrap_err().is_cancelled());
        let (_release_d, _d) = blocked(sem, 3, &tx);
        assert_none_starts(&mut rx).await;

        release_a.send(()).unwrap();
        assert_eq!(next(&mut rx).await, 3);
        assert_none_starts(&mut rx).await;
    }
}
