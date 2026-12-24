use std::path::PathBuf;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::routing::{get, post, put};
use tower_http::services::{ServeDir, ServeFile};

use crate::api::{
    datasets as datasets_api, environments as environments_api, jennifer as jennifer_api,
    monitor_boards as monitor_boards_api, monitor_transfer as monitor_transfer_api,
    pool as pool_api, presets as presets_api, request_mix as request_mix_api, runs as runs_api,
    scenario_groups as scenario_groups_api, scenarios as scenarios_api, schedules as schedules_api,
    settings as settings_api, step_templates as step_templates_api, test_runs as test_runs_api,
    worker_health as worker_health_api,
};
use crate::dispatcher::SharedDispatcher;
use crate::grpc::coordinator::CoordinatorState;
use crate::store::Db;

#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub coord: CoordinatorState,
    pub dispatcher: SharedDispatcher,
    pub ui_dir: Option<PathBuf>,
    /// Runtime effective op-config limits (DB override ?? seed). Decision points
    /// read accessors (e.g. `settings.dataset_max_rows()`). The single authority
    /// for per-request limits incl. worker capacity. Spec §B2''.
    pub settings: crate::settings::SettingsState,
    /// IANA timezone for cron evaluation (spec §3). main.rs parses
    /// `--scheduler-timezone` once and injects it so the scheduler loop AND the
    /// REST handlers (next_run_at calc, preview-next) share one source of truth.
    pub scheduler_tz: chrono_tz::Tz,
    /// 운영실 모니터 감독자 (ops-monitor ①a).
    pub monitor: crate::monitor::MonitorSupervisor,
}

/// 데이터셋 업로드 본문 상한(8b). 행 수 제한은 run-create 게이트(8c)에서 — 여기선 넉넉한 메모리 천장만.
const DATASET_UPLOAD_BODY_LIMIT: usize = 256 * 1024 * 1024; // 256 MiB
/// pod 선 요청은 이름 3개(512바이트씩)와 도메인 번호뿐이다.
const POD_SERIES_BODY_LIMIT: usize = 16 * 1024;

pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/version", get(version))
        .route(
            "/scenarios",
            post(scenarios_api::create).get(scenarios_api::list),
        )
        .route("/scenario-groups/assign", post(scenario_groups_api::assign))
        .route("/scenario-groups/rename", post(scenario_groups_api::rename))
        .route(
            "/scenarios/{id}",
            get(scenarios_api::get)
                .put(scenarios_api::update)
                .delete(scenarios_api::delete),
        )
        .route("/scenarios/{id}/runs", get(runs_api::list_for_scenario))
        .route(
            "/scenarios/{id}/request-mix/preview",
            post(request_mix_api::preview),
        )
        .route(
            "/scenarios/{id}/runs/compare.csv",
            get(runs_api::compare_csv),
        )
        .route(
            "/scenarios/{id}/runs/compare.xlsx",
            get(runs_api::compare_xlsx),
        )
        .route(
            "/scenarios/{id}/runs/compare-insights.csv",
            get(runs_api::compare_insights_csv),
        )
        .route("/runs", post(runs_api::create))
        .route("/runs/{id}", get(runs_api::get))
        .route("/runs/{id}/metrics", get(runs_api::metrics))
        .route("/runs/{id}/report", get(runs_api::report))
        .route("/runs/{id}/report.csv", get(runs_api::report_csv))
        .route("/runs/{id}/report.xlsx", get(runs_api::report_xlsx))
        .route(
            "/runs/{id}/report-insights.csv",
            get(runs_api::report_insights_csv),
        )
        .route(
            "/runs/{id}/report-stairs.csv",
            get(runs_api::report_stairs_csv),
        )
        .route(
            "/runs/{id}/report-request-mix.csv",
            get(runs_api::report_request_mix_csv),
        )
        .route("/runs/{id}/abort", post(runs_api::abort_run))
        .route("/runs/{id}/label", put(runs_api::update_label))
        .route("/runs/{id}/jennifer", get(jennifer_api::run_metrics))
        .route("/runs/{id}/jennifer/pods", get(jennifer_api::run_pods))
        .route(
            "/runs/{id}/worker-health/seconds",
            get(worker_health_api::seconds),
        )
        .route(
            "/runs/{id}/jennifer/pods/series",
            post(jennifer_api::run_pod_series).layer(DefaultBodyLimit::max(POD_SERIES_BODY_LIMIT)),
        )
        .route(
            "/datasets",
            post(datasets_api::upload)
                .get(datasets_api::list)
                .layer(DefaultBodyLimit::max(DATASET_UPLOAD_BODY_LIMIT)),
        )
        .route(
            "/datasets/preview",
            post(datasets_api::preview).layer(DefaultBodyLimit::max(DATASET_UPLOAD_BODY_LIMIT)),
        )
        .route(
            "/datasets/{id}",
            get(datasets_api::get).delete(datasets_api::delete),
        )
        .route("/datasets/{id}/rows", get(datasets_api::rows))
        .route(
            "/scenarios/{id}/presets",
            post(presets_api::create).get(presets_api::list),
        )
        .route(
            "/presets/{id}",
            get(presets_api::get)
                .put(presets_api::update)
                .delete(presets_api::delete),
        )
        .route(
            "/environments",
            post(environments_api::create).get(environments_api::list),
        )
        .route(
            "/environments/{id}",
            get(environments_api::get)
                .put(environments_api::update)
                .delete(environments_api::delete),
        )
        .route(
            "/monitor-boards",
            post(monitor_boards_api::create).get(monitor_boards_api::list),
        )
        .route("/monitor-boards/export", post(monitor_transfer_api::export))
        .route(
            "/monitor-boards/import/analyze",
            post(monitor_transfer_api::analyze_import)
                .layer(DefaultBodyLimit::max(32 * 1024 * 1024)),
        )
        .route(
            "/monitor-boards/import",
            post(monitor_transfer_api::import).layer(DefaultBodyLimit::max(32 * 1024 * 1024)),
        )
        .route(
            "/monitor-boards/preview-check",
            post(monitor_boards_api::preview_check),
        )
        .route(
            "/monitor-boards/{id}",
            get(monitor_boards_api::get)
                .put(monitor_boards_api::update)
                .delete(monitor_boards_api::delete),
        )
        .route(
            "/monitor-boards/{id}/start",
            post(monitor_boards_api::start),
        )
        .route("/monitor-boards/{id}/stop", post(monitor_boards_api::stop))
        .route(
            "/monitor-boards/{id}/latency-stats",
            put(monitor_boards_api::set_latency_stats),
        )
        .route(
            "/monitor-boards/{id}/status",
            get(monitor_boards_api::status),
        )
        .route(
            "/monitor-boards/{id}/panels/{panel_id}/records/{at_ms}",
            get(monitor_boards_api::record),
        )
        .route(
            "/monitor-boards/{id}/panels/{panel_id}/check-now",
            post(monitor_boards_api::check_now),
        )
        .route(
            "/schedules",
            post(schedules_api::create).get(schedules_api::list),
        )
        .route("/schedules/preview-next", post(schedules_api::preview_next))
        .route(
            "/schedules/{id}",
            get(schedules_api::get)
                .put(schedules_api::update)
                .delete(schedules_api::delete),
        )
        .route("/schedules/{id}/events", get(schedules_api::events))
        .route(
            "/step-templates",
            post(step_templates_api::create).get(step_templates_api::list),
        )
        .route(
            "/step-templates/{id}",
            get(step_templates_api::get)
                .put(step_templates_api::update)
                .delete(step_templates_api::delete),
        )
        .route(
            "/jennifer/connection",
            get(jennifer_api::get_connection)
                .put(jennifer_api::put_connection)
                .delete(jennifer_api::delete_connection),
        )
        .route("/jennifer/baselines", put(jennifer_api::put_baselines))
        .route("/jennifer/domains", get(jennifer_api::list_domains))
        .route("/settings", get(settings_api::list))
        .route(
            "/settings/{key}",
            put(settings_api::put).delete(settings_api::delete),
        )
        .route("/test-runs", post(test_runs_api::create))
        .route("/pool/workers", get(pool_api::list_workers))
        .route(
            "/pool/workers/{id}",
            axum::routing::patch(pool_api::patch_worker),
        )
        .route(
            "/pool/workers/{id}/exclude",
            axum::routing::post(pool_api::exclude_worker),
        );

    let mut app = Router::new().nest("/api", api);

    if let Some(dir) = &state.ui_dir {
        // SPA fallback: serve static files from `dir`, and for any path that
        // doesn't resolve to a file (e.g. client-side routes like
        // `/scenarios/01ABC`) hand the request off to `index.html` so the SPA
        // router can take over.
        //
        // Use `ServeDir::fallback`, NOT `not_found_service`. Both wire the
        // same fallback service, but `not_found_service` wraps it in
        // `SetStatus<_, 404>` (see tower-http 0.6 ServeDir source), forcing
        // the response status to 404 regardless of what the inner service
        // returned. So `index.html` would still be served, but the browser
        // would observe HTTP 404 — breaking React Router on hard refresh
        // and lighting up any frontend error monitor watching for 4xx.
        // `fallback` preserves the inner ServeFile's 200, which is what an
        // SPA actually wants. (Captured in CLAUDE.md Slice 2 gotchas.)
        let index = dir.join("index.html");
        let serve = ServeDir::new(dir).fallback(ServeFile::new(index));
        app = app.fallback_service(serve);
    }

    // bundle 빌드 + --ui-dir 미지정 → 임베드 UI를 fallback으로 서빙(SPA fallback 포함).
    #[cfg(feature = "bundle")]
    if state.ui_dir.is_none() {
        app = app.fallback(crate::bundle::serve_embedded_ui);
    }

    app.with_state(state)
}

/// `GET /api/version` 응답. 필드는 `version` **하나만** — 경로·호스트명·설정값을
/// 얹지 않는다(공개 표면 최소화, R4).
/// 필드 추가 시 UI `VersionSchema`(`.strict()`)도 함께 — 안 하면 헤더 배지가 조용히 사라진다.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct VersionResponse {
    pub version: String,
}

async fn version() -> axum::Json<VersionResponse> {
    axum::Json(VersionResponse {
        version: env!("CARGO_PKG_VERSION").to_string(),
    })
}
