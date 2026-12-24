pub mod api;
pub mod app;
pub mod auto_stop;
pub mod binding;
#[cfg(feature = "bundle")]
pub mod bundle;
pub mod connection_mode;
pub mod datasets;
pub mod dispatcher;
pub mod error;
pub mod export;
pub mod failure_fields;
pub mod grpc;
#[cfg(feature = "in-process")]
pub mod in_process;
pub mod insights;
pub mod jennifer;
pub mod latency_basis;
pub mod latency_stats;
pub mod launch;
pub mod live_edge;
pub mod monitor;
pub mod percentile_name;
mod redact;
pub mod report;
pub mod request_mix;
pub mod sample;
pub mod schedule;
pub mod settings;
pub mod setup_run;
pub mod setup_share;
pub mod speed_bands;
pub mod stair;
pub mod stair_live;
pub mod stair_monitor;
pub mod steady;
pub mod store;
pub mod validity;
pub mod worker_health;

/// 필터에 쿠키 라이브러리 로그를 `info`로 묶는 지시문을 더한다 — 쿠키 값이 `debug`에 남지 않게.
/// 컨트롤러 바이너리와 TUI가 로그 구독자를 설치할 때 쓴다(부하기는 `handicap_worker::quiet_cookie_log`).
pub fn quiet_cookie_log(base: tracing_subscriber::EnvFilter) -> tracing_subscriber::EnvFilter {
    handicap_engine::QUIET_COOKIE_LOG.iter().fold(base, |f, d| {
        f.add_directive(d.parse().expect("valid directive"))
    })
}

#[cfg(test)]
mod quiet_cookie_log_tests {
    use tracing_subscriber::EnvFilter;

    #[test]
    fn quiet_cookie_log_adds_cookie_store_directive() {
        let f = super::quiet_cookie_log(EnvFilter::new("debug"));
        let s = f.to_string();
        assert!(s.contains("cookie_store=info"), "{s}");
        assert!(s.contains("cookie_store::cookie_store=info"), "{s}");
        assert!(s.contains("debug"), "{s}");
    }
}
