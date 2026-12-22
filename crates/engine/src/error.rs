use thiserror::Error;

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("scenario parse: {0}")]
    ScenarioParse(#[from] serde_yaml::Error),
    #[error("template: unknown variable {0}")]
    UnknownVar(String),
    #[error("template: malformed expression near '{0}'")]
    MalformedTemplate(String),
    #[error("http: {0}")]
    Http(#[from] reqwest::Error),
    #[error("all VUs failed ({failed}/{total}){}", .cause.as_ref().map(|c| format!(": {c}")).unwrap_or_default())]
    AllVusFailed {
        failed: u32,
        total: u32,
        cause: Option<String>,
    },
    #[error("histogram: {0}")]
    Histogram(String),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("extract failed: {0}")]
    ExtractFailed(String),
    #[error("template: cannot cast {var} value {value:?} to {cast}")]
    CastFailed {
        var: String,
        cast: &'static str,
        value: String,
    },
    #[error("준비 스텝 {step_id} 실패: {kind}{}", .var.as_ref().map(|v| format!(" ({v})")).unwrap_or_default())]
    SetupFailed {
        step_id: String,
        kind: &'static str,
        var: Option<String>,
        /// 실패한 요청의 상태 코드 — `status_assert`·`http_status`일 때만. 글자(`Display`)에는 싣지 않는다.
        status: Option<u16>,
    },
    #[error("aborted")]
    Aborted,
    /// 잘못된 본문 검사 줄 (body-check R9). 글은 스텝 이름·id·줄 번호·적힌 규칙의 사유뿐이다.
    #[error("{0}")]
    BodyCheckInvalid(String),
    /// 받은 요청별 목표 계획으로 이 시나리오를 실행할 수 없다(흐름 수·값·부하기 자리).
    #[error("요청별 목표 계획이 시나리오와 맞지 않아 실행하지 않았습니다")]
    RequestMixMismatch,
}

pub type Result<T> = std::result::Result<T, EngineError>;

/// Value-free rendering of `e` for the persisted run message (`AllVusFailed.cause`
/// → worker `phase_for_result` → gRPC `RunStatus.message` → controller
/// `truncate_message` → the `runs.message` DB column → `GET /api/runs/{id}` →
/// UI). **Allowlist, not denylist**: a new `EngineError` variant must be
/// reviewed and explicitly added to an arm here before its `Display` output can
/// reach a persisted record. The exclusion arm below names every excluded
/// variant explicitly (no `_` catch-all) so that adding a new `EngineError`
/// variant fails this match at *compile time* instead of silently falling
/// through to `None` with no review signal — the fail-closed *behavior* is
/// identical to a catch-all (message falls back to the byte-identical
/// pre-cause `"all VUs failed (N/N)"` form, same as before Task 2), only the
/// compile-time enforcement differs.
///
/// `Http(#[from] reqwest::Error)` is the concrete reason for allowlist-over-
/// denylist: its `Display` renders URLs (`… for url
/// (https://user:pass@host/?token=…)`). It is not reachable as a VU-killer
/// today — transport failures become `Ok(ExecOutcome{error})`, not `Err`, in
/// `executor.rs::execute_step` — but `#[from]` means one future `?` could make
/// it reachable; a denylist would then silently start persisting URLs the day
/// that happens. Same reasoning keeps `Io` (may embed local paths) and
/// `ExtractFailed` (may embed response-body/JSON-parse-error snippets) off the
/// allowlist.
pub fn safe_cause(e: &EngineError) -> Option<String> {
    match e {
        // Authoring-time text only (variable/step name, YAML syntax, a
        // histogram config string) — never a resolved runtime value.
        EngineError::ScenarioParse(_)
        | EngineError::UnknownVar(_)
        | EngineError::MalformedTemplate(_)
        | EngineError::Histogram(_) => Some(e.to_string()),
        // 스텝 id + 고정 분류 글자 + 변수 이름뿐이다(값 없음).
        EngineError::SetupFailed { .. } => Some(e.to_string()),
        // 스텝 이름·id·줄 번호 + 적힌 규칙의 사유 — 서버 값·렌더한 값은 없다.
        EngineError::BodyCheckInvalid(_) => Some(e.to_string()),
        // 고정 글이다.
        EngineError::RequestMixMismatch => Some(e.to_string()),
        // Name + target type only — never the resolved value. `value` is the
        // post-render, fully-resolved secret this function exists to drop
        // (see executor.rs::render_json_value).
        EngineError::CastFailed { var, cast, .. } => {
            Some(format!("template: cannot cast {var} to {cast}"))
        }
        // Http (URL-bearing, see above), Io (may embed local paths),
        // ExtractFailed (may embed response-body/JSON-parse-error snippets),
        // AllVusFailed (not a per-VU cause — it's the very error this cause
        // gets embedded into), Aborted (already excluded by the caller before
        // this is ever invoked) — each named explicitly, not a wildcard.
        EngineError::Http(_)
        | EngineError::Io(_)
        | EngineError::ExtractFailed(_)
        | EngineError::AllVusFailed { .. }
        | EngineError::Aborted => None,
    }
}

/// 로그 줄(`warn!` 등)에 싣는 값 없는 글. `safe_cause`가 글을 주면 그것, 아니면 종류 이름과
/// 값이 없는 정보만 — `Http`는 `classify_send_error`의 종류(주소·응답 바이트 없음, ADR-0050),
/// `Io`는 `ErrorKind` 이름, `ExtractFailed`는 글 없이 종류 이름. `Debug`·`Display`는 풀린 값
/// (`CastFailed.value`)·주소(`Http`)·응답 본문 조각(`ExtractFailed`)을 실을 수 있어 로그에 쓰지 않는다.
/// `_` 갈래가 없어 새 `EngineError` 종류는 여기서 컴파일이 막힌다.
pub fn log_safe_text(e: &EngineError) -> String {
    if let Some(text) = safe_cause(e) {
        return text;
    }
    match e {
        EngineError::Http(h) => {
            format!(
                "http: {}",
                crate::error_kind::classify_send_error(h).as_str()
            )
        }
        EngineError::Io(io) => format!("io: {:?}", io.kind()),
        EngineError::ExtractFailed(_) => "extract_failed".to_string(),
        // `cause`는 runner가 `safe_cause`의 글로만 채운다.
        EngineError::AllVusFailed { .. } => e.to_string(),
        EngineError::Aborted => "aborted".to_string(),
        // 아래 종류는 `safe_cause`가 글을 준다 — 그 규칙이 바뀌어도 종류 이름만 나간다.
        EngineError::ScenarioParse(_) => "scenario_parse".to_string(),
        EngineError::UnknownVar(_) => "unknown_var".to_string(),
        EngineError::MalformedTemplate(_) => "malformed_template".to_string(),
        EngineError::Histogram(_) => "histogram".to_string(),
        EngineError::CastFailed { .. } => "cast_failed".to_string(),
        EngineError::SetupFailed { .. } => "setup_failed".to_string(),
        EngineError::BodyCheckInvalid(_) => "body_check_invalid".to_string(),
        EngineError::RequestMixMismatch => "request_mix_mismatch".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `cause: None` is only reachable at the type level *via the cancel path*:
    /// cancel early-returns `Err(Aborted)` before `AllVusFailed` is ever
    /// constructed (see runner.rs), so no reachable cancel input can carry a
    /// cancel-tainted cause. It is NOT otherwise unreachable at runtime — two
    /// live producers exist: (1) an all-VUs-*panic* run drains through the
    /// `JoinError` arm of the post-spawn drain loop (`while let Some(res) =
    /// set.join_next().await` in `run_scenario`/`run_scenario_vu_curve`),
    /// *outside* the spawn closure that calls `cause.set(..)`, so a genuine
    /// all-panics run produces `cause: None` with no cancel involved; (2) since
    /// Task-2-follow-up, `safe_cause` (above) is an allowlist, so a
    /// non-allowlisted `EngineError` variant (e.g. `Http`/`Io`/`ExtractFailed`)
    /// is a second live producer of `cause: None` — its `Display` is
    /// deliberately withheld from `runs.message`. This test asserts the
    /// `#[error]` attribute keeps the pre-Task-2 message byte-identical
    /// whenever `cause` ends up `None` for any of the above reasons, so those
    /// runs see zero regression in their message.
    #[test]
    fn all_vus_failed_display_without_cause_is_byte_identical_to_pre_cause_message() {
        let err = EngineError::AllVusFailed {
            failed: 2,
            total: 2,
            cause: None,
        };
        assert_eq!(err.to_string(), "all VUs failed (2/2)");
    }

    #[test]
    fn all_vus_failed_display_with_cause_appends_sampled_cause() {
        let err = EngineError::AllVusFailed {
            failed: 1,
            total: 1,
            cause: Some("template: unknown variable token".to_string()),
        };
        assert_eq!(
            err.to_string(),
            "all VUs failed (1/1): template: unknown variable token"
        );
    }

    #[test]
    fn safe_cause_allowlists_unknown_var_display_unchanged() {
        let e = EngineError::UnknownVar("token".to_string());
        assert_eq!(
            safe_cause(&e).as_deref(),
            Some("template: unknown variable token")
        );
    }

    /// The security regression at the unit level (see also the acceptance test
    /// `all_vus_failed_cast_failed_cause_redacts_secret_value` in
    /// `tests/all_vus_failed.rs`): the redacted message must carry the var name
    /// + target type but explicitly must NOT contain the resolved value.
    #[test]
    fn safe_cause_redacts_cast_failed_value() {
        let secret = "eyJhbGciOiJIUzI1NiJ9.super-secret-payload.sig";
        let e = EngineError::CastFailed {
            var: "{{billing_token}}".to_string(),
            cast: "num",
            value: secret.to_string(),
        };
        let msg = safe_cause(&e).expect("CastFailed is allowlisted (redacted)");
        assert_eq!(msg, "template: cannot cast {{billing_token}} to num");
        assert!(
            !msg.contains(secret),
            "redacted cause must not contain the resolved value, got: {msg}"
        );
    }

    #[test]
    fn log_safe_text_drops_cast_failed_value() {
        let secret = "SECRET_CAST_VALUE_7f3a";
        let e = EngineError::CastFailed {
            var: "{{billing_token}}".to_string(),
            cast: "num",
            value: secret.to_string(),
        };
        assert!(
            format!("{e:?}").contains(secret),
            "전제: Debug는 값을 싣는다"
        );
        let text = log_safe_text(&e);
        assert_eq!(text, "template: cannot cast {{billing_token}} to num");
        assert!(!text.contains(secret), "{text}");
    }

    #[test]
    fn log_safe_text_drops_extract_failed_text() {
        let secret = "SECRET_BODY_SNIPPET_91c2";
        let e = EngineError::ExtractFailed(format!("body not JSON: {secret}"));
        let text = log_safe_text(&e);
        assert_eq!(text, "extract_failed");
        assert!(!text.contains(secret), "{text}");
    }

    #[test]
    fn log_safe_text_keeps_io_kind_only() {
        let e = EngineError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "/home/someone/SECRET_PATH_e4b1",
        ));
        let text = log_safe_text(&e);
        assert_eq!(text, "io: NotFound");
    }

    #[test]
    fn log_safe_text_all_vus_failed_keeps_counts_and_safe_cause() {
        let e = EngineError::AllVusFailed {
            failed: 2,
            total: 3,
            cause: Some("template: unknown variable token".to_string()),
        };
        assert_eq!(
            log_safe_text(&e),
            "all VUs failed (2/3): template: unknown variable token"
        );
        assert_eq!(log_safe_text(&EngineError::Aborted), "aborted");
    }

    /// 적힌 규칙의 사유뿐이라 `safe_cause`가 글을 준다(종류 이름 `body_check_invalid` 갈래는 그 규칙이
    /// 바뀔 때의 대비).
    #[test]
    fn log_safe_text_body_check_invalid_keeps_authoring_text() {
        let e = EngineError::BodyCheckInvalid("본문 검사 오류 — 스텝 「x」".into());
        assert_eq!(log_safe_text(&e), e.to_string());
    }

    /// 주소에 토큰이 든 진짜 `reqwest::Error`(닫힌 포트로 보내 연결 실패). `Display`·`Debug`는
    /// 주소를 싣지만 로그 글에는 종류 이름만 남는다.
    #[tokio::test]
    async fn log_safe_text_drops_url_from_http_error() {
        let secret = "SECRET_QUERY_TOKEN_5d0e";
        let port = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        let err = reqwest::Client::new()
            .get(format!("http://127.0.0.1:{port}/pay?token={secret}"))
            .send()
            .await
            .expect_err("닫힌 포트");
        let e = EngineError::Http(err);
        assert!(
            e.to_string().contains(secret),
            "전제: Display는 주소를 싣는다: {e}"
        );
        assert!(
            format!("{e:?}").contains(secret),
            "전제: Debug도 주소를 싣는다"
        );
        let text = log_safe_text(&e);
        assert!(!text.contains(secret), "{text}");
        assert!(!text.contains("127.0.0.1"), "{text}");
        // 종류(`connect_refused` 등)는 이 기계의 연결 처리에 따라 다를 수 있다.
        assert!(text.starts_with("http: "), "{text}");
    }

    #[test]
    fn safe_cause_denylists_non_allowlisted_variants_by_default() {
        let extract_err = EngineError::ExtractFailed("no match: $.body".to_string());
        assert_eq!(safe_cause(&extract_err), None);

        let io_err = EngineError::Io(std::io::Error::other("disk full"));
        assert_eq!(safe_cause(&io_err), None);

        let aborted = EngineError::Aborted;
        assert_eq!(safe_cause(&aborted), None);
    }
}
