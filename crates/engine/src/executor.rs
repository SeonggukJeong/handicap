use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use reqwest::cookie::CookieStore;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

use crate::cast::{Cast, coerce_bool, coerce_json, coerce_num, parse_cast_leaf};
use crate::charset;
use crate::checks::{BodyText, CheckValues, failure_json, judge_body, render_check_values};
use crate::error::{EngineError, Result};
use crate::extract::{
    ParsedBody, ResponseFacts, evaluate as evaluate_extracts, evaluate_lenient,
    evaluate_lenient_seeded, evaluate_seeded, evaluate_with_defaults,
    evaluate_with_defaults_seeded, has_default,
};
use crate::extract_path::refused_path;
use crate::failure_fields::FailureBody;
use crate::scenario::{Body, CookieJarMode, HttpMethod, HttpStep};
use crate::status_rule::{StatusVerdict, judge_status, status_error_text};
use crate::template::{TemplateContext, render, render_collecting};
use crate::trace::{HttpTrace, TracedRequest, TracedResponse};

/// HTTP 클라이언트(연결 보관함). 쿠키는 만들 때 단 쿠키 통에 쌓인다 — 도착률 run의 이어 쓰는
/// 통로는 빌려 가는 사용자의 통을 바꿔 끼워 세션을 나눈다(`lanes`).
pub struct VuClient {
    inner: reqwest::Client,
    /// When true, the client is instrumented (resolver+connector) and `execute_step`
    /// brackets `send()` in the timing task-local. False ⇒ byte-identical to pre-feature.
    measure_phases: bool,
}

impl VuClient {
    /// Back-compat constructor: 30s total request timeout, no phase instrumentation,
    /// no separate connect timeout. trace/test-run 경로(`trace.rs`)가 이걸
    /// 쓰므로 E3 노브는 그 경로에 자동으로 미적용된다(spec §2 Non-goal).
    pub fn new(cookie_mode: CookieJarMode) -> Result<Self> {
        Self::with_timeout(cookie_mode, Duration::from_secs(30), false, None)
    }

    /// Build a client with an explicit total request timeout and optional phase
    /// instrumentation. Outside tests only `new` calls this (30s default + off + None);
    /// load runs build their clients through `lanes::ClientSpec::build` → `with_provider`.
    pub fn with_timeout(
        cookie_mode: CookieJarMode,
        timeout: Duration,
        measure_phases: bool,
        connect_timeout: Option<Duration>,
    ) -> Result<Self> {
        Self::with_cookies(cookie_mode, timeout, measure_phases, connect_timeout, &[])
    }

    /// `with_timeout`에 준비 벌의 쿠키를 먼저 넣은 새 jar를 붙인다. 쿠키는 순서대로
    /// `set_cookies`로 넣고, 읽을 수 없는 주소·헤더는 건너뛴다. `Off`면 쿠키를 무시한다.
    ///
    /// `connect_timeout`이 `None`이면 `ClientBuilder::connect_timeout`을 **호출하지 않는다**
    /// — 미설정 run의 byte-identical 불변식(spec §8).
    pub fn with_cookies(
        cookie_mode: CookieJarMode,
        timeout: Duration,
        measure_phases: bool,
        connect_timeout: Option<Duration>,
        cookies: &[crate::setup_bundle::SetCookie],
    ) -> Result<Self> {
        Self::with_provider(
            crate::lanes::jar_with(cookie_mode, cookies),
            timeout,
            measure_phases,
            connect_timeout,
            None,
        )
    }

    /// 쿠키 통을 받아 만든다. `None`이면 쿠키를 쓰지 않는다. `counter`가 있으면 새로 맺은 연결을
    /// 거기에 센다(부하 run만).
    pub(crate) fn with_provider<C: CookieStore + 'static>(
        provider: Option<Arc<C>>,
        timeout: Duration,
        measure_phases: bool,
        connect_timeout: Option<Duration>,
        counter: Option<Arc<crate::conn_counter::ConnCounter>>,
    ) -> Result<Self> {
        let mut builder = Self::base_builder(timeout, connect_timeout);
        if let Some(provider) = provider {
            builder = builder.cookie_provider(provider);
        }
        if let Some(counter) = counter {
            builder = crate::conn_counter::install(builder, counter);
        }
        if measure_phases {
            builder = crate::conn_timing::install(builder);
        }
        let inner = builder.build()?;
        Ok(Self {
            inner,
            measure_phases,
        })
    }

    /// `with_provider`와 `recording`이 공유하는 builder 몫. `connect_timeout`이 `None`이면 호출하지 않는다.
    fn base_builder(
        timeout: Duration,
        connect_timeout: Option<Duration>,
    ) -> reqwest::ClientBuilder {
        let mut builder = reqwest::Client::builder()
            .timeout(timeout)
            .user_agent("handicap/0.1");
        if let Some(ct) = connect_timeout {
            builder = builder.connect_timeout(ct);
        }
        builder
    }

    /// 준비 실행용: 받은 `Set-Cookie`를 적는 jar를 붙이고(쿠키 `Auto`일 때만), 1초 넘게 쉰
    /// 연결은 다시 쓰지 않는다(서버가 쉬는 연결을 끊는 순간에 보내 실패하지 않게).
    /// 부하용 클라이언트는 이 설정을 받지 않는다.
    pub(crate) fn recording(
        cookie_mode: CookieJarMode,
        timeout: Duration,
        connect_timeout: Option<Duration>,
    ) -> Result<(Self, Option<Arc<crate::setup_runner::RecordingJar>>)> {
        let mut builder =
            Self::base_builder(timeout, connect_timeout).pool_idle_timeout(Duration::from_secs(1));
        let jar = match cookie_mode {
            CookieJarMode::Auto => {
                let jar = Arc::new(crate::setup_runner::RecordingJar::default());
                builder = builder.cookie_provider(jar.clone());
                Some(jar)
            }
            CookieJarMode::Off => None,
        };
        let inner = builder.build()?;
        Ok((
            Self {
                inner,
                measure_phases: false,
            },
            jar,
        ))
    }
}

#[derive(Debug, Clone)]
pub struct ExecOutcome {
    pub step_id: String,
    pub status: u16,
    pub latency: Duration,
    /// 보내기 시작부터 본문을 다 받은 직후(또는 실패한 시각)까지. 헤더까지(`latency`)와
    /// 같은 시계 하나로 잰다. 보내기 실패면 `latency`와 같다.
    pub total: Duration,
    /// Body-download time (headers-received → body-complete). `Some` only on the
    /// success path (`bytes().await` reached); `None` on transport failure. TTFB is
    /// `latency` (measured at `send().await`, before body). Phase-breakdown (B7-C).
    pub download: Option<Duration>,
    /// DNS resolution time — `Some` only when this request opened a NEW connection
    /// (reused connections ⇒ `None`). Transaction breakdown (this slice).
    pub dns: Option<Duration>,
    /// connect(TCP+TLS) time (= connect_total − dns). `Some` only on a new connection.
    pub connect: Option<Duration>,
    /// Server-wait time (= latency − connect_total). `Some` whenever measuring (per request).
    pub wait: Option<Duration>,
    pub error: Option<String>,
    /// Transport send-failure classification (spec 2026-08-01 §3.1) — `Some` only on
    /// the send-Err arm; `None` on success or a post-send body-read failure.
    pub error_kind: Option<crate::error_kind::ErrorKind>,
    /// Coarse failure class — `Some` exactly when `error` is `Some`.
    pub error_class: Option<ErrorClass>,
    pub extracted: BTreeMap<String, String>,
    /// 실패 응답 칸(body-check B1, spec R2): 그 요청이 실패했고 스텝에 `failure_fields`가 있을 때만
    /// 읽은 응답 JSON(옮김) 또는 「JSON 아님」·「본문 없음」. 성공·칸 없는 스텝이면 `None`(할당 없음).
    pub failure_body: Option<Box<FailureBody>>,
}

/// Where in [`execute_step_with`] a step failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorClass {
    Send,
    ReadBody,
    StatusAssert,
    HttpStatus,
    /// 본문 검사 줄 실패(body-check A1, spec R2) — 상태 코드 판정을 통과한 뒤에만.
    BodyCheck,
    Extract,
}

/// Recursively render `{{var}}`/`${ENV}` in every string leaf of a JSON value.
/// Numbers, booleans, null, and object keys are preserved unchanged.
fn render_json_value(
    value: &serde_json::Value,
    ctx: &TemplateContext<'_>,
) -> Result<serde_json::Value> {
    use serde_json::Value;
    Ok(match value {
        Value::String(s) => match parse_cast_leaf(s) {
            // :str 캐스트 = bare 토큰을 문자열로(접미사만 제거).
            Some((bare, Cast::Str)) => Value::String(render(&bare, ctx)?),
            Some((bare, Cast::Num)) => {
                let r = render(&bare, ctx)?; // strict: 미바인딩이면 여기서 UnknownVar
                coerce_num(&r).ok_or(EngineError::CastFailed {
                    var: bare,
                    cast: "num",
                    value: r,
                })?
            }
            Some((bare, Cast::Bool)) => {
                let r = render(&bare, ctx)?;
                coerce_bool(&r).ok_or(EngineError::CastFailed {
                    var: bare,
                    cast: "bool",
                    value: r,
                })?
            }
            Some((bare, Cast::Json)) => {
                let r = render(&bare, ctx)?;
                coerce_json(&r).ok_or(EngineError::CastFailed {
                    var: bare,
                    cast: "json",
                    value: r,
                })?
            }
            // 캐스트 없음/미지원 keyword/혼합/env → parse_cast_leaf None → 원문 s 그대로 렌더(byte-identical).
            None => Value::String(render(s, ctx)?),
        },
        Value::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(render_json_value(item, ctx)?);
            }
            Value::Array(out)
        }
        Value::Object(map) => {
            let mut out = serde_json::Map::with_capacity(map.len());
            for (k, v) in map {
                out.insert(k.clone(), render_json_value(v, ctx)?); // object keys preserved verbatim — only string-leaf values are rendered
            }
            Value::Object(out)
        }
        // Number / Bool / Null — preserved as-is.
        other => other.clone(),
    })
}

/// How a step's `extract` list treats an item that cannot be extracted.
/// `Strict` (default everywhere): the first failure errors the step; an item's
/// `default` substitutes for a failed extraction.
/// `Lenient` (conditional-loop bodies): failed items are simply absent from
/// `extracted` and, apart from a refused path (below), never become a step error.
/// `StrictNoDefaults` (setup section): like `Strict`, but `default` never
/// substitutes — the first failure errors the step.
/// In every mode a path outside the allowed grammar ([`refused_path`]) is a step
/// error, `default` or not: it is a scenario mistake, not a missing value.
/// No mode extracts when an error already exists before extraction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtractMode {
    Strict,
    Lenient,
    /// Like `Strict`, but an item's `default` never substitutes for a failed
    /// extraction: the first failure errors the step.
    StrictNoDefaults,
}

/// [`execute_step_with`] in [`ExtractMode::Strict`].
///
/// Sends unconditionally: the blank-URL guard ([`crate::blank_guard::check`]) is
/// applied by the callers (`runner.rs` `Step::Http`, `trace.rs`), not here — any
/// new caller must apply it before calling.
pub async fn execute_step(
    client: &VuClient,
    step: &HttpStep,
    ctx: &TemplateContext<'_>,
) -> Result<ExecOutcome> {
    execute_step_with(client, step, ctx, ExtractMode::Strict).await
}

/// Render, send and extract one http step.
///
/// Sends unconditionally: the blank-URL guard ([`crate::blank_guard::check`]) is
/// applied by the callers (`runner.rs` `Step::Http`, `trace.rs`), not here — any
/// new caller must apply it before calling.
pub async fn execute_step_with(
    client: &VuClient,
    step: &HttpStep,
    ctx: &TemplateContext<'_>,
    mode: ExtractMode,
) -> Result<ExecOutcome> {
    let url = render(&step.request.url, ctx)?;
    let mut headers = HeaderMap::new();
    for (k, v) in &step.request.headers {
        let v = render(v, ctx)?;
        let name = HeaderName::from_bytes(k.as_bytes())
            .map_err(|e| EngineError::MalformedTemplate(format!("header name {k}: {e}")))?;
        let value = HeaderValue::from_str(&v)
            .map_err(|e| EngineError::MalformedTemplate(format!("header value {k}: {e}")))?;
        headers.insert(name, value);
    }

    let method = match step.request.method {
        HttpMethod::Get => reqwest::Method::GET,
        HttpMethod::Post => reqwest::Method::POST,
        HttpMethod::Put => reqwest::Method::PUT,
        HttpMethod::Patch => reqwest::Method::PATCH,
        HttpMethod::Delete => reqwest::Method::DELETE,
        HttpMethod::Head => reqwest::Method::HEAD,
        HttpMethod::Options => reqwest::Method::OPTIONS,
    };

    let mut req = client.inner.request(method, &url).headers(headers);
    if let Some(secs) = step.timeout_seconds.filter(|s| *s > 0) {
        req = req.timeout(Duration::from_secs(u64::from(secs)));
    }

    if let Some(body) = &step.request.body {
        req = match body {
            Body::Json(v) => {
                let rendered = render_json_value(v, ctx)?;
                req.json(&rendered)
            }
            Body::Form(map) => {
                let mut rendered = BTreeMap::new();
                for (k, v) in map {
                    rendered.insert(k.clone(), render(v, ctx)?); // keys are authored identifiers, not user data — render values only
                }
                req.form(&rendered)
            }
            Body::Raw(s) => {
                let rendered = render(s, ctx)?;
                req.body(rendered)
            }
        };
    }

    let started = Instant::now();
    let (outcome, timing) = crate::conn_timing::send_collecting(req, client.measure_phases).await;
    let latency = started.elapsed();

    // Phase decomposition (only when measuring). `wait` is meaningful on any successful send
    // (server processing); dns/connect only when this request opened a new connection.
    let (dns, connect, wait) = if client.measure_phases {
        let lat_us = latency.as_micros().min(u64::MAX as u128) as u64;
        let wait = Some(Duration::from_micros(
            lat_us.saturating_sub(timing.connect_total_us),
        ));
        if timing.connect_total_us > 0 {
            let tcp_tls = timing.connect_total_us.saturating_sub(timing.dns_us);
            (
                Some(Duration::from_micros(timing.dns_us)),
                Some(Duration::from_micros(tcp_tls)),
                wait,
            )
        } else {
            (None, None, wait)
        }
    } else {
        (None, None, None)
    };

    match outcome {
        Ok(resp) => {
            let status = resp.status().as_u16();
            // Collect headers + Set-Cookie before consuming the response.
            let resp_headers: Vec<(String, String)> = resp
                .headers()
                .iter()
                .filter_map(|(k, v)| {
                    v.to_str()
                        .ok()
                        .map(|s| (k.as_str().to_string(), s.to_string()))
                })
                .collect();
            let set_cookies: Vec<String> = resp
                .headers()
                .get_all(reqwest::header::SET_COOKIE)
                .iter()
                .filter_map(|v| v.to_str().ok().map(String::from))
                .collect();
            let dl_start = Instant::now();
            let body_result = resp.bytes().await;
            let total = started.elapsed();
            let body_bytes = match body_result {
                Ok(b) => b,
                Err(e) => {
                    return Ok(ExecOutcome {
                        step_id: step.id.clone(),
                        status,
                        latency,
                        total,
                        download: None, // body read failed → no clean download sample
                        dns,
                        connect,
                        wait,
                        error: Some(format!("read body: {}", e.without_url())),
                        error_kind: None, // post-send body-read failure — not a send-failure classification target
                        error_class: Some(ErrorClass::ReadBody),
                        extracted: BTreeMap::new(),
                        failure_body: no_body(step),
                    });
                }
            };
            let download = Some(dl_start.elapsed());

            let mut error: Option<String> = None;
            let mut error_class: Option<ErrorClass> = None;
            let verdict = judge_status(&step.assert, status);
            match verdict {
                StatusVerdict::Pass => {}
                StatusVerdict::Mismatch => {
                    error = status_error_text(&step.assert, status, verdict);
                    error_class = Some(ErrorClass::StatusAssert);
                }
                StatusVerdict::DefaultRule => {
                    error = status_error_text(&step.assert, status, verdict);
                    error_class = Some(ErrorClass::HttpStatus);
                }
            }

            // 본문 검사(spec R2): 상태 코드를 통과한 요청만, 적힌 순서로 처음 실패한 줄에서 멈춘다.
            // 본문 줄이 없으면 여기서 아무것도 만들지 않는다(파싱·할당 0 — 아래 추출도 옛 길 그대로).
            let mut seed: Option<ParsedBody> = None;
            if error.is_none() && step.body_checks().next().is_some() {
                let parsed = ParsedBody::new();
                let failed = judge_body(
                    step.body_checks(),
                    &body_bytes,
                    &parsed,
                    BodyText::new(step.response_charset, &resp_headers),
                    CheckValues::Ctx(ctx),
                    false,
                );
                if failed.is_some() {
                    error = Some("body check".to_string());
                    error_class = Some(ErrorClass::BodyCheck);
                }
                seed = Some(parsed);
            }

            let mut extracted = BTreeMap::new();
            if error.is_none() && !step.extract.is_empty() {
                let facts = ResponseFacts {
                    status,
                    headers: &resp_headers,
                    set_cookies: &set_cookies,
                    body: &body_bytes,
                };
                // 본문 검사가 읽은 JSON(`seed`)은 추출이 넘겨받아 다시 읽지 않는다(R6 「JSON 한 번」).
                match mode {
                    ExtractMode::Strict if has_default(&step.extract) => {
                        let o = match seed.take() {
                            Some(p) => evaluate_with_defaults_seeded(&step.extract, &facts, p),
                            None => evaluate_with_defaults(&step.extract, &facts),
                        };
                        extracted = o.extracted;
                        if let Some(e) = o.error {
                            error = Some(e.to_string());
                        }
                    }
                    ExtractMode::Strict | ExtractMode::StrictNoDefaults => {
                        let r = match seed.take() {
                            Some(p) => evaluate_seeded(&step.extract, &facts, p),
                            None => evaluate_extracts(&step.extract, &facts),
                        };
                        match r {
                            Ok(map) => extracted = map,
                            Err(e) => error = Some(e.to_string()),
                        }
                    }
                    ExtractMode::Lenient => {
                        extracted = match seed.take() {
                            Some(p) => evaluate_lenient_seeded(&step.extract, &facts, p),
                            None => evaluate_lenient(&step.extract, &facts),
                        }
                    }
                }
                if let Some(refused) = refused_path(&step.extract) {
                    error = Some(refused.to_string());
                }
                if error.is_some() {
                    error_class = Some(ErrorClass::Extract);
                }
            }

            // 실패 응답 칸: 실패했고 칸이 있을 때만 JSON을 읽어 넘긴다. 본문 검사 실패면 그 판정이 읽은
            // `seed`를, 상태 코드 실패·추출 실패면(추출이 `seed`를 가져갔다) 새로 읽는다.
            let failure_body = (error.is_some() && step.failure_fields.is_some()).then(|| {
                Box::new(failure_json(
                    &body_bytes,
                    seed,
                    BodyText::new(step.response_charset, &resp_headers),
                ))
            });

            Ok(ExecOutcome {
                step_id: step.id.clone(),
                status,
                latency,
                total,
                download,
                dns,
                connect,
                wait,
                error,
                error_kind: None,
                error_class,
                extracted,
                failure_body,
            })
        }
        Err(e) => {
            // 분류를 먼저 바인딩한다 — `without_url()`이 `e`를 소비하므로
            // 리터럴 안에서 `&e`를 뒤에 쓰면 E0382(borrow after move)다.
            let error_kind = crate::error_kind::classify_send_error(&e);
            Ok(ExecOutcome {
                step_id: step.id.clone(),
                status: 0,
                latency,
                total: latency,
                download: None,
                dns: None,
                connect: None,
                wait: None,
                // reqwest 최상위 Display는 URL(크레덴셜 포함 가능)을 렌더하므로
                // without_url()로 벗겨서 담는다(ADR-0050 / roadmap §B27).
                // 현재 소비자는 runner의 is_some() 불리언뿐이지만, 새 sink가
                // 붙어도 안전하도록 소스에서 차단한다.
                error: Some(e.without_url().to_string()),
                error_kind: Some(error_kind),
                error_class: Some(ErrorClass::Send),
                extracted: BTreeMap::new(),
                failure_body: no_body(step),
            })
        }
    }
}

/// 본문이 없는 실패(보내기·본문 읽기 실패) — 칸이 있을 때만 「본문 없음」.
fn no_body(step: &HttpStep) -> Option<Box<FailureBody>> {
    step.failure_fields
        .as_ref()
        .map(|_| Box::new(FailureBody::NoBody))
}

/// Response bodies larger than this are truncated in the trace. UI display cap:
/// the editor shows a short inline preview and the full body in a modal. Per-step,
/// so worst-case trace memory ≈ max_requests × this. Future: expose via an options
/// menu (see docs/roadmap.md §B2'' "운영 상한 관리자 화면").
const MAX_TRACE_BODY_BYTES: usize = 1024 * 1024;

/// Lenient+collecting JSON render (trace sibling of `render_json_value`): renders
/// every string leaf via `render_collecting`, preserving numbers/bools/null and
/// object keys, and appending unresolved token names to `unbound`.
fn render_json_collecting(
    value: &serde_json::Value,
    ctx: &TemplateContext<'_>,
    unbound: &mut Vec<String>,
) -> serde_json::Value {
    use serde_json::Value;
    match value {
        Value::String(s) => match parse_cast_leaf(s) {
            Some((bare, Cast::Str)) => Value::String(render_collecting(&bare, ctx, unbound)),
            Some((bare, Cast::Num)) => {
                let r = render_collecting(&bare, ctx, unbound);
                coerce_num(&r).unwrap_or(Value::String(r)) // best-effort: 실패 시 문자열
            }
            Some((bare, Cast::Bool)) => {
                let r = render_collecting(&bare, ctx, unbound);
                coerce_bool(&r).unwrap_or(Value::String(r))
            }
            Some((bare, Cast::Json)) => {
                let r = render_collecting(&bare, ctx, unbound);
                coerce_json(&r).unwrap_or(Value::String(r)) // best-effort: 실패 시 문자열
            }
            // 캐스트 없음/미지원 keyword/혼합/env → parse_cast_leaf None → 원문 s 그대로 렌더(byte-identical).
            None => Value::String(render_collecting(s, ctx, unbound)),
        },
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|i| render_json_collecting(i, ctx, unbound))
                .collect(),
        ),
        Value::Object(map) => {
            let mut out = serde_json::Map::with_capacity(map.len());
            for (k, v) in map {
                out.insert(k.clone(), render_json_collecting(v, ctx, unbound));
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

/// 요청이 참조하는 `names`(refresh: request 변수) 인덱스 — 실행 시작 시 1회
/// (spec 2026-10-17-genvar-per-request §4.3). **렌더러 자신의 수집 경로를 재사용**하고,
/// `execute_step`의 렌더 지점(url·헤더 값·JSON·form 값·raw·본문 검사 값)과 lockstep이다 — 새 렌더
/// 필드를 추가하면 여기도 추가할 것(빠뜨리면 그 필드에서만 반복 값이 나간다).
/// 수집 sink는 미해결 `{{x}}`와 `${X}`를 구분 없이 담으므로, env에 `names`를 더미로
/// 넣어 `${f}`가 수집되지 않게 하고 `loop_index: Some(0)`로 `${loop_index}`도 막은 뒤
/// `names`와 교집합한다(`${BASE_URL}` 같은 다른 env 이름은 교집합에서 빠진다).
/// `dummy_env`(names를 빈 값으로 담은 맵)와 `index`(name→인덱스)는 호출부가 run당 1회
/// 만들어 넘긴다 — 수집분을 `index`로 1회 순회해 O(토큰 수), 결과는 정렬·중복 제거된 인덱스.
pub(crate) fn request_flow_refs(
    step: &HttpStep,
    dummy_env: &BTreeMap<String, String>,
    index: &std::collections::HashMap<String, usize>,
) -> Vec<usize> {
    let vars: BTreeMap<String, String> = BTreeMap::new();
    let ctx = TemplateContext {
        vars: &vars,
        env: dummy_env,
        vu_id: 0,
        iter_id: 0,
        loop_index: Some(0),
    };
    let req = &step.request;
    let mut unbound: Vec<String> = Vec::new();
    render_collecting(&req.url, &ctx, &mut unbound);
    for v in req.headers.values() {
        render_collecting(v, &ctx, &mut unbound);
    }
    match &req.body {
        Some(Body::Json(v)) => {
            render_json_collecting(v, &ctx, &mut unbound);
        }
        Some(Body::Form(map)) => {
            for v in map.values() {
                render_collecting(v, &ctx, &mut unbound);
            }
        }
        Some(Body::Raw(s)) => {
            render_collecting(s, &ctx, &mut unbound);
        }
        None => {}
    }
    // 본문 검사 값(정규식 제외)도 요청마다 렌더한다(body-check A1 R1).
    render_check_values(step.body_checks(), &ctx, &mut unbound);
    let hit: std::collections::BTreeSet<usize> = unbound
        .iter()
        .filter_map(|u| index.get(u).copied())
        .collect();
    hit.into_iter().collect()
}

/// 메서드 → (trace 행에 적는 대문자 글자, reqwest 메서드). 전송 trace와 차단 trace 행이 같이 쓴다.
pub(crate) fn method_parts(m: &HttpMethod) -> (&'static str, reqwest::Method) {
    match m {
        HttpMethod::Get => ("GET", reqwest::Method::GET),
        HttpMethod::Post => ("POST", reqwest::Method::POST),
        HttpMethod::Put => ("PUT", reqwest::Method::PUT),
        HttpMethod::Patch => ("PATCH", reqwest::Method::PATCH),
        HttpMethod::Delete => ("DELETE", reqwest::Method::DELETE),
        HttpMethod::Head => ("HEAD", reqwest::Method::HEAD),
        HttpMethod::Options => ("OPTIONS", reqwest::Method::OPTIONS),
    }
}

/// Trace sibling of [`execute_step`]: renders leniently (collecting unbound tokens)
/// and KEEPS the resolved request + response detail. Never errors — failures are
/// captured in the returned `HttpTrace.error`. Does not touch the load hot path.
///
/// Sends unconditionally: the blank-URL guard ([`crate::blank_guard::check`]) is
/// applied by the callers (`runner.rs` `Step::Http`, `trace.rs`), not here — any
/// new caller must apply it before calling.
pub async fn execute_step_traced(
    client: &VuClient,
    step: &HttpStep,
    ctx: &TemplateContext<'_>,
) -> HttpTrace {
    execute_step_traced_with(client, step, ctx, ExtractMode::Strict).await
}

/// [`execute_step_traced`] with an explicit [`ExtractMode`].
///
/// Sends unconditionally: the blank-URL guard ([`crate::blank_guard::check`]) is
/// applied by the callers (`runner.rs` `Step::Http`, `trace.rs`), not here — any
/// new caller must apply it before calling.
pub async fn execute_step_traced_with(
    client: &VuClient,
    step: &HttpStep,
    ctx: &TemplateContext<'_>,
    mode: ExtractMode,
) -> HttpTrace {
    send_rendered_trace(render_traced(client, step, ctx), step, mode).await
}

/// trace 요청의 렌더 절반 — url·헤더 값·본문(JSON 문자열 leaf·캐스트 leaf·form 값·raw)을
/// `render_collecting`으로 렌더해 보낼 요청과 화면용 사본, 미바인딩 이름을 만든다.
/// 아직 아무것도 보내지 않는다. 보내는 절반은 [`send_rendered_trace`].
pub(crate) struct RenderedTrace {
    pub(crate) request: TracedRequest,
    /// 요청 전체와 본문 검사 값에서 모은 미바인딩 이름(첫 등장 순, 중복 없음). 요청에서 모은
    /// 이름이 앞에 오고(`request_unbound`개), 본문 검사 값에만 나온 이름이 그 뒤에 온다.
    pub(crate) unbound_vars: Vec<String>,
    /// `unbound_vars` 앞쪽 중 요청 렌더(url·헤더·본문)에서 나온 이름 수.
    request_unbound: usize,
    /// 본문 검사 줄마다 미리 푼 기대값([`render_check_values`] — 변수 없는 줄은 빈 `Vec`).
    pub(crate) check_values: Vec<Vec<String>>,
    builder: reqwest::RequestBuilder,
    build_error: Option<String>,
}

impl RenderedTrace {
    /// 요청 자체(url·헤더·본문)에 풀리지 않은 이름이 있는가 — 부하 경로의 엄격 렌더가 실패할 자리.
    /// 본문 검사 값은 부하에서도 너그럽게 렌더하므로(R1) 세지 않는다.
    pub(crate) fn request_has_unbound(&self) -> bool {
        self.request_unbound > 0
    }
}

pub(crate) fn render_traced(
    client: &VuClient,
    step: &HttpStep,
    ctx: &TemplateContext<'_>,
) -> RenderedTrace {
    let mut unbound: Vec<String> = Vec::new();
    let url = render_collecting(&step.request.url, ctx, &mut unbound);

    let (method_str, method) = method_parts(&step.request.method);

    let mut header_display: BTreeMap<String, String> = BTreeMap::new();
    let mut headers = HeaderMap::new();
    let mut build_error: Option<String> = None;
    for (k, v) in &step.request.headers {
        let rv = render_collecting(v, ctx, &mut unbound);
        header_display.insert(k.clone(), rv.clone());
        match (
            HeaderName::from_bytes(k.as_bytes()),
            HeaderValue::from_str(&rv),
        ) {
            (Ok(name), Ok(val)) => {
                headers.insert(name, val);
            }
            _ => {
                if build_error.is_none() {
                    build_error = Some(format!("invalid header {k}"));
                }
            }
        }
    }

    // Render + record the body (display form) and attach to the request builder.
    let mut body_display: Option<String> = None;
    let mut req = client.inner.request(method, &url).headers(headers);
    if let Some(secs) = step.timeout_seconds.filter(|s| *s > 0) {
        req = req.timeout(Duration::from_secs(u64::from(secs)));
    }
    if let Some(body) = &step.request.body {
        req = match body {
            Body::Json(v) => {
                let rendered = render_json_collecting(v, ctx, &mut unbound);
                body_display = serde_json::to_string(&rendered).ok();
                req.json(&rendered)
            }
            Body::Form(map) => {
                let mut rendered = BTreeMap::new();
                for (k, v) in map {
                    rendered.insert(k.clone(), render_collecting(v, ctx, &mut unbound));
                }
                body_display = Some(
                    rendered
                        .iter()
                        .map(|(k, v)| format!("{k}={v}"))
                        .collect::<Vec<_>>()
                        .join("&"),
                );
                req.form(&rendered)
            }
            Body::Raw(s) => {
                let rendered = render_collecting(s, ctx, &mut unbound);
                body_display = Some(rendered.clone());
                req.body(rendered)
            }
        };
    }

    // A token may render in the url, headers, and body, so the same name can be
    // collected non-consecutively — Vec::dedup only collapses *adjacent* dups.
    // De-duplicate order-preservingly (keep first occurrence) so unbound_vars is a set.
    let mut seen = std::collections::HashSet::new();
    unbound.retain(|name| seen.insert(name.clone()));
    let request_unbound = unbound.len();
    // 본문 검사 값(정규식 제외)도 렌더해 미바인딩 이름을 더한다(R1) — 요청 쪽 이름 뒤, 중복 없이.
    let mut check_unbound: Vec<String> = Vec::new();
    let check_values = render_check_values(step.body_checks(), ctx, &mut check_unbound);
    unbound.extend(
        check_unbound
            .into_iter()
            .filter(|name| seen.insert(name.clone())),
    );
    let request = TracedRequest {
        method: method_str.to_string(),
        url,
        headers: header_display,
        body: body_display,
    };
    RenderedTrace {
        request,
        unbound_vars: unbound,
        request_unbound,
        check_values,
        builder: req,
        build_error,
    }
}

/// [`render_traced`]가 지은 요청을 보내고 응답·추출을 담는다.
pub(crate) async fn send_rendered_trace(
    rendered: RenderedTrace,
    step: &HttpStep,
    mode: ExtractMode,
) -> HttpTrace {
    let RenderedTrace {
        request,
        unbound_vars: unbound,
        request_unbound: _,
        check_values,
        builder: req,
        build_error,
    } = rendered;
    let started = std::time::Instant::now();
    let outcome = req.send().await;
    let latency_ms = started.elapsed().as_millis().min(u64::MAX as u128) as u64;

    let resp = match outcome {
        Ok(r) => r,
        // 분류는 부하 경로 전용(ExecOutcome.error_kind) — trace 비대상, spec 2026-08-01 §2.
        Err(e) => {
            let timed_out = e.is_timeout();
            return HttpTrace {
                request,
                response: None,
                extracted: BTreeMap::new(),
                unbound_vars: unbound,
                // reqwest 최상위 Display가 렌더하는 URL을 벗겨서 담는다 — 이 문자열이
                // 어떤 sink로 흘러도 안전하도록 소스에서 차단(ADR-0050 / roadmap §B27).
                // ⚠ 이것으로 test-run 화면의 시크릿 노출이 해소되는 건 아니다:
                // 같은 HttpTrace의 `request.url`(위 `TracedRequest`)이 resolved URL을
                // 그대로 담고 TestRunPanel이 이를 렌더한다(의도된 동작 — "무엇을 보냈나"를
                // 보여주는 패널이다). 화면 노출은 §B27에 열린 채로 남는다.
                error: Some(build_error.unwrap_or_else(|| e.without_url().to_string())),
                timed_out,
            };
        }
    };

    let status = resp.status().as_u16();
    let resp_headers: Vec<(String, String)> = resp
        .headers()
        .iter()
        .filter_map(|(k, v)| {
            v.to_str()
                .ok()
                .map(|s| (k.as_str().to_string(), s.to_string()))
        })
        .collect();
    let set_cookies: Vec<String> = resp
        .headers()
        .get_all(reqwest::header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok().map(String::from))
        .collect();
    let dl_start = std::time::Instant::now();
    let body_bytes = match resp.bytes().await {
        Ok(b) => b,
        Err(e) => {
            let timed_out = e.is_timeout();
            return HttpTrace {
                request,
                response: Some(TracedResponse {
                    status,
                    latency_ms,
                    download_ms: None,
                    headers: resp_headers.iter().cloned().collect(),
                    set_cookies,
                    body: String::new(),
                    body_truncated: false,
                }),
                extracted: BTreeMap::new(),
                unbound_vars: unbound,
                error: Some(format!("read body: {}", e.without_url())),
                timed_out,
            };
        }
    };
    let download_ms = Some(dl_start.elapsed().as_millis().min(u64::MAX as u128) as u64);

    // 화면 글자(A3): 인코딩은 전체 바이트로 고르고 앞 1 MiB만 푼다. 푼 글자는 자르지 않는다 —
    // `body_truncated`는 바이트 길이 기준 그대로(모니터가 「응답 본문이 너무 큼」으로 쓴다).
    let full_len = body_bytes.len();
    let body_truncated = full_len > MAX_TRACE_BODY_BYTES;
    let choice = charset::choose(step.response_charset, &resp_headers, &body_bytes);
    let body = charset::trace_text(choice, &body_bytes, MAX_TRACE_BODY_BYTES);

    let mut error: Option<String> = build_error;
    if error.is_none() {
        let verdict = judge_status(&step.assert, status);
        error = status_error_text(&step.assert, status, verdict);
    }

    // 본문 검사(R2·R8): 부하 경로(`execute_step_with`)와 같은 자리·같은 판정기. 화면용 `body`는
    // 잘렸어도 판정은 잘리지 않은 `body_bytes` 전체로 한다(부하와 같은 답). 실패 글은 R2 trace 꼴 —
    // 기대값은 적힌 글자 그대로(미리 푼 `check_values`는 판정에만 쓰고 글에 싣지 않는다).
    let mut seed: Option<ParsedBody> = None;
    if error.is_none() && step.body_checks().next().is_some() {
        let parsed = ParsedBody::new();
        if let Some(f) = judge_body(
            step.body_checks(),
            &body_bytes,
            &parsed,
            BodyText::new(step.response_charset, &resp_headers),
            CheckValues::Pre(&check_values),
            true,
        ) {
            error = Some(f.trace_text());
        }
        seed = Some(parsed);
    }

    let mut extracted = BTreeMap::new();
    if error.is_none() && !step.extract.is_empty() {
        let facts = ResponseFacts {
            status,
            headers: &resp_headers,
            set_cookies: &set_cookies,
            body: &body_bytes,
        };
        // 본문 검사가 읽은 JSON(`seed`)은 추출이 넘겨받아 다시 읽지 않는다(부하 경로와 같다).
        match mode {
            ExtractMode::Strict if has_default(&step.extract) => {
                let o = match seed {
                    Some(p) => evaluate_with_defaults_seeded(&step.extract, &facts, p),
                    None => evaluate_with_defaults(&step.extract, &facts),
                };
                extracted = o.extracted;
                if let Some(e) = o.error {
                    error = Some(e.to_string());
                }
            }
            ExtractMode::Strict | ExtractMode::StrictNoDefaults => {
                let r = match seed {
                    Some(p) => evaluate_seeded(&step.extract, &facts, p),
                    None => evaluate_extracts(&step.extract, &facts),
                };
                match r {
                    Ok(map) => extracted = map,
                    Err(e) => error = Some(e.to_string()),
                }
            }
            ExtractMode::Lenient => {
                extracted = match seed {
                    Some(p) => evaluate_lenient_seeded(&step.extract, &facts, p),
                    None => evaluate_lenient(&step.extract, &facts),
                }
            }
        }
        if let Some(refused) = refused_path(&step.extract) {
            error = Some(refused.to_string());
        }
    }

    HttpTrace {
        request,
        response: Some(TracedResponse {
            status,
            latency_ms,
            download_ms,
            headers: resp_headers.into_iter().collect(),
            set_cookies,
            body,
            body_truncated,
        }),
        extracted,
        unbound_vars: unbound,
        error,
        timed_out: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::{
        Assertion, Body, Decode, DisabledRows, Extract, HttpMethod, HttpStep, Request, StatusExpect,
    };
    use std::collections::BTreeMap;
    use wiremock::matchers::{body_json, body_string_contains, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn lenient_step(url: String, assert: Vec<Assertion>) -> HttpStep {
        let body_ex = |var: &str, path: &str| Extract::Body {
            decode: None,
            claim: None,
            var: var.into(),
            path: path.into(),
            default: None,
        };
        HttpStep {
            id: "01HX0000000000000000000009".into(),
            name: "poll".into(),
            request: Request {
                method: HttpMethod::Get,
                url,
                headers: BTreeMap::new(),
                body: None,
                disabled: DisabledRows::default(),
            },
            assert,
            extract: vec![body_ex("code", "$.code"), body_ex("orderId", "$.orderId")],
            timeout_seconds: None,
            think_time: None,
            response_charset: None,
            failure_fields: None,
        }
    }

    async fn mock_poll(status: u16) -> MockServer {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/poll"))
            .respond_with(ResponseTemplate::new(status).set_body_string(r#"{"code":"WAIT"}"#))
            .mount(&server)
            .await;
        server
    }

    #[tokio::test]
    async fn lenient_mode_missing_extract_is_not_error() {
        let server = mock_poll(200).await;
        let step = lenient_step(format!("{}/poll", server.uri()), vec![]);
        let vars = BTreeMap::new();
        let env = empty_env();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let client = VuClient::new(crate::scenario::CookieJarMode::Off).unwrap();
        let outcome = execute_step_with(&client, &step, &ctx, ExtractMode::Lenient)
            .await
            .unwrap();
        assert!(outcome.error.is_none(), "error: {:?}", outcome.error);
        assert_eq!(
            outcome.extracted,
            BTreeMap::from([("code".to_string(), "WAIT".to_string())])
        );
    }

    #[tokio::test]
    async fn strict_mode_same_response_errors() {
        let server = mock_poll(200).await;
        let step = lenient_step(format!("{}/poll", server.uri()), vec![]);
        let vars = BTreeMap::new();
        let env = empty_env();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let client = VuClient::new(crate::scenario::CookieJarMode::Off).unwrap();
        let outcome = execute_step(&client, &step, &ctx).await.unwrap();
        assert!(outcome.error.is_some());
        assert!(outcome.extracted.is_empty());
    }

    #[tokio::test]
    async fn lenient_mode_assert_failure_skips_extract() {
        let server = mock_poll(503).await;
        let step = lenient_step(
            format!("{}/poll", server.uri()),
            vec![Assertion::Status(StatusExpect::One(200))],
        );
        let vars = BTreeMap::new();
        let env = empty_env();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let client = VuClient::new(crate::scenario::CookieJarMode::Off).unwrap();
        let outcome = execute_step_with(&client, &step, &ctx, ExtractMode::Lenient)
            .await
            .unwrap();
        assert!(outcome.error.is_some());
        assert!(outcome.extracted.is_empty());
    }

    #[tokio::test]
    async fn lenient_traced_missing_extract_is_not_error() {
        let server = mock_poll(200).await;
        let step = lenient_step(format!("{}/poll", server.uri()), vec![]);
        let vars = BTreeMap::new();
        let env = empty_env();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let client = VuClient::new(crate::scenario::CookieJarMode::Off).unwrap();
        let trace = execute_step_traced_with(&client, &step, &ctx, ExtractMode::Lenient).await;
        assert!(trace.error.is_none(), "error: {:?}", trace.error);
        assert_eq!(
            trace.extracted,
            BTreeMap::from([("code".to_string(), "WAIT".to_string())])
        );
        let strict = execute_step_traced(&client, &step, &ctx).await;
        assert!(strict.error.is_some());
        assert!(strict.extracted.is_empty());
    }

    fn empty_env() -> BTreeMap<String, String> {
        BTreeMap::new()
    }

    /// bind 후 drop한 포트 — OS가 즉시 거절하므로 transport 실패가 결정적이다.
    fn dead_port_url() -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        drop(l);
        format!("http://{addr}/secret-path")
    }

    fn step_at(url: &str) -> HttpStep {
        HttpStep {
            id: "01HX0000000000000000000042".into(),
            name: "redaction".into(),
            request: Request {
                method: HttpMethod::Get,
                url: url.to_string(),
                headers: BTreeMap::new(),
                body: None,
                disabled: DisabledRows::default(),
            },
            assert: vec![],
            extract: vec![],
            timeout_seconds: None,
            think_time: None,
            response_charset: None,
            failure_fields: None,
        }
    }

    #[tokio::test]
    async fn send_error_string_never_carries_the_url() {
        // ADR-0050 / roadmap §B27: 최상위 reqwest Display는 URL(크레덴셜 포함
        // 가능)을 렌더한다. 두 경로 모두 without_url()로 벗겨야 한다.
        let url = dead_port_url();
        let vars = BTreeMap::new();
        let env = empty_env();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let step = step_at(&url);
        let client = VuClient::new(crate::scenario::CookieJarMode::Off).unwrap();

        // ① 부하 경로 (executor.rs:304)
        let outcome = execute_step(&client, &step, &ctx).await.unwrap();
        let load_err = outcome.error.expect("transport 실패");
        assert!(
            !load_err.contains("secret-path") && !load_err.contains("127.0.0.1"),
            "부하 경로 에러 문자열에 URL이 남았다: {load_err}"
        );

        // ② trace 경로 (executor.rs:470) — HttpTrace.error는 TestRunPanel로 실도달한다.
        let trace = execute_step_traced(&client, &step, &ctx).await;
        let trace_err = trace.error.expect("transport 실패");
        assert!(
            !trace_err.contains("secret-path") && !trace_err.contains("127.0.0.1"),
            "trace 경로 에러 문자열에 URL이 남았다: {trace_err}"
        );
    }

    #[tokio::test]
    async fn extract_token_from_body_succeeds() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/login"))
            .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"access_token":"T0K3N"}"#))
            .mount(&server)
            .await;

        let step = HttpStep {
            id: "01HX0000000000000000000001".into(),
            name: "login".into(),
            request: Request {
                method: HttpMethod::Post,
                url: format!("{}/login", server.uri()),
                headers: BTreeMap::new(),
                body: None,
                disabled: DisabledRows::default(),
            },
            assert: vec![],
            extract: vec![Extract::Body {
                decode: None,
                claim: None,
                var: "token".into(),
                path: "$.access_token".into(),
                default: None,
            }],
            timeout_seconds: None,
            think_time: None,
            response_charset: None,
            failure_fields: None,
        };
        let vars = BTreeMap::new();
        let env = empty_env();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let client = VuClient::new(crate::scenario::CookieJarMode::Off).unwrap();
        let outcome = execute_step(&client, &step, &ctx).await.unwrap();
        assert_eq!(outcome.status, 200);
        assert!(outcome.error.is_none(), "no error: {:?}", outcome.error);
        assert_eq!(
            outcome.extracted.get("token").map(String::as_str),
            Some("T0K3N")
        );
    }

    #[tokio::test]
    async fn decode_jwt_claim_same_in_load_and_trace() {
        use base64::Engine as _;
        use base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let payload = URL_SAFE_NO_PAD.encode(r#"{"sub":"u-9f3k","tenant":"t_1"}"#);
        let jwt = format!("eyJhbGciOiJub25lIn0.{payload}.c2ln");
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/login"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("Authorization", format!("Bearer {jwt}").as_str())
                    .set_body_string(format!(r#"{{"access_token":"{jwt}"}}"#)),
            )
            .mount(&server)
            .await;

        let step = HttpStep {
            id: "01HX0000000000000000000001".into(),
            name: "login".into(),
            request: Request {
                method: HttpMethod::Post,
                url: format!("{}/login", server.uri()),
                headers: BTreeMap::new(),
                body: None,
                disabled: DisabledRows::default(),
            },
            assert: vec![],
            extract: vec![
                Extract::Body {
                    var: "uid".into(),
                    path: "$.access_token".into(),
                    decode: Some(Decode::Jwt),
                    claim: Some("$.sub".into()),
                    default: None,
                },
                Extract::Header {
                    var: "tenant".into(),
                    name: "Authorization".into(),
                    decode: Some(Decode::Jwt),
                    claim: Some("$.tenant".into()),
                    default: None,
                },
            ],
            timeout_seconds: None,
            think_time: None,
            response_charset: None,
            failure_fields: None,
        };
        let vars = BTreeMap::new();
        let env = empty_env();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let client = VuClient::new(crate::scenario::CookieJarMode::Off).unwrap();
        let load = execute_step(&client, &step, &ctx).await.unwrap();
        assert!(load.error.is_none(), "load error: {:?}", load.error);
        assert_eq!(
            load.extracted.get("uid").map(String::as_str),
            Some("u-9f3k")
        );
        assert_eq!(
            load.extracted.get("tenant").map(String::as_str),
            Some("t_1")
        );
        let trace = execute_step_traced(&client, &step, &ctx).await;
        assert!(trace.error.is_none(), "trace error: {:?}", trace.error);
        assert_eq!(trace.extracted, load.extracted);
    }

    #[tokio::test]
    async fn extract_failure_records_step_error() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/empty"))
            .respond_with(ResponseTemplate::new(200).set_body_string("{}"))
            .mount(&server)
            .await;

        let step = HttpStep {
            id: "01HX0000000000000000000002".into(),
            name: "x".into(),
            request: Request {
                method: HttpMethod::Get,
                url: format!("{}/empty", server.uri()),
                headers: BTreeMap::new(),
                body: None,
                disabled: DisabledRows::default(),
            },
            assert: vec![],
            extract: vec![Extract::Body {
                decode: None,
                claim: None,
                var: "t".into(),
                path: "$.no".into(),
                default: None,
            }],
            timeout_seconds: None,
            think_time: None,
            response_charset: None,
            failure_fields: None,
        };
        let vars = BTreeMap::new();
        let env = empty_env();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let client = VuClient::new(crate::scenario::CookieJarMode::Off).unwrap();
        let outcome = execute_step(&client, &step, &ctx).await.unwrap();
        assert!(outcome.error.is_some(), "expected error");
        assert!(outcome.extracted.is_empty());
    }

    #[tokio::test]
    async fn form_body_values_are_templated() {
        let server = MockServer::start().await;
        // 치환이 됐을 때만(user=alice) 200, 아니면 매칭 실패로 404.
        Mock::given(method("POST"))
            .and(path("/login"))
            .and(body_string_contains("user=alice"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;

        let mut form = BTreeMap::new();
        form.insert("user".to_string(), "{{username}}".to_string());
        let step = HttpStep {
            id: "01HX0000000000000000000010".into(),
            name: "login".into(),
            request: Request {
                method: HttpMethod::Post,
                url: format!("{}/login", server.uri()),
                headers: BTreeMap::new(),
                body: Some(Body::Form(form)),
                disabled: DisabledRows::default(),
            },
            assert: vec![],
            extract: vec![],
            timeout_seconds: None,
            think_time: None,
            response_charset: None,
            failure_fields: None,
        };
        let mut vars = BTreeMap::new();
        vars.insert("username".to_string(), "alice".to_string());
        let env = empty_env();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let client = VuClient::new(crate::scenario::CookieJarMode::Off).unwrap();
        let outcome = execute_step(&client, &step, &ctx).await.unwrap();
        assert_eq!(
            outcome.status, 200,
            "form value must be templated to user=alice"
        );
        assert!(outcome.error.is_none(), "no error: {:?}", outcome.error);
    }

    #[tokio::test]
    async fn json_body_string_leaves_are_templated_numbers_preserved() {
        let server = MockServer::start().await;
        // user는 치환되어 "alice", age는 number 30 그대로여야 매칭 → 200.
        Mock::given(method("POST"))
            .and(path("/signup"))
            .and(body_json(serde_json::json!({ "user": "alice", "age": 30 })))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;

        let step = HttpStep {
            id: "01HX0000000000000000000011".into(),
            name: "signup".into(),
            request: Request {
                method: HttpMethod::Post,
                url: format!("{}/signup", server.uri()),
                headers: BTreeMap::new(),
                body: Some(Body::Json(serde_json::json!({
                    "user": "{{username}}",
                    "age": 30
                }))),
                disabled: DisabledRows::default(),
            },
            assert: vec![],
            extract: vec![],
            timeout_seconds: None,
            think_time: None,
            response_charset: None,
            failure_fields: None,
        };
        let mut vars = BTreeMap::new();
        vars.insert("username".to_string(), "alice".to_string());
        let env = empty_env();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let client = VuClient::new(crate::scenario::CookieJarMode::Off).unwrap();
        let outcome = execute_step(&client, &step, &ctx).await.unwrap();
        assert_eq!(
            outcome.status, 200,
            "JSON string leaf must template (user=alice) and number 30 must be preserved"
        );
        assert!(outcome.error.is_none(), "no error: {:?}", outcome.error);
    }

    #[tokio::test]
    async fn form_body_unknown_var_propagates_err() {
        let mut form = BTreeMap::new();
        form.insert("user".to_string(), "{{missing}}".to_string());
        let step = HttpStep {
            id: "01HX0000000000000000000012".into(),
            name: "x".into(),
            request: Request {
                method: HttpMethod::Post,
                url: "http://127.0.0.1:1/x".into(),
                headers: BTreeMap::new(),
                body: Some(Body::Form(form)),
                disabled: DisabledRows::default(),
            },
            assert: vec![],
            extract: vec![],
            timeout_seconds: None,
            think_time: None,
            response_charset: None,
            failure_fields: None,
        };
        let vars = BTreeMap::new();
        let env = empty_env();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let client = VuClient::new(crate::scenario::CookieJarMode::Off).unwrap();
        let result = execute_step(&client, &step, &ctx).await;
        assert!(
            matches!(result, Err(EngineError::UnknownVar(_))),
            "got: {result:?}"
        );
    }

    #[tokio::test]
    async fn json_body_unknown_var_propagates_err() {
        let step = HttpStep {
            id: "01HX0000000000000000000013".into(),
            name: "x".into(),
            request: Request {
                method: HttpMethod::Post,
                url: "http://127.0.0.1:1/x".into(),
                headers: BTreeMap::new(),
                body: Some(Body::Json(serde_json::json!({ "user": "{{missing}}" }))),
                disabled: DisabledRows::default(),
            },
            assert: vec![],
            extract: vec![],
            timeout_seconds: None,
            think_time: None,
            response_charset: None,
            failure_fields: None,
        };
        let vars = BTreeMap::new();
        let env = empty_env();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let client = VuClient::new(crate::scenario::CookieJarMode::Off).unwrap();
        let result = execute_step(&client, &step, &ctx).await;
        assert!(
            matches!(result, Err(EngineError::UnknownVar(_))),
            "got: {result:?}"
        );
    }

    #[tokio::test]
    async fn traced_step_captures_request_response_and_unbound() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/ping"))
            .respond_with(
                ResponseTemplate::new(201)
                    .insert_header("x-trace", "yes")
                    .set_body_string("pong-body"),
            )
            .mount(&server)
            .await;

        let mut headers = BTreeMap::new();
        headers.insert("x-token".to_string(), "{{missing}}".to_string()); // unbound → empty
        let step = HttpStep {
            id: "01HX0000000000000000000002".into(),
            name: "ping".into(),
            request: Request {
                method: HttpMethod::Get,
                url: format!("{}/ping", server.uri()),
                headers,
                body: None,
                disabled: DisabledRows::default(),
            },
            assert: vec![],
            extract: vec![],
            timeout_seconds: None,
            think_time: None,
            response_charset: None,
            failure_fields: None,
        };
        let vars = BTreeMap::new();
        let env = empty_env();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let client = VuClient::new(crate::scenario::CookieJarMode::Off).unwrap();
        let t = execute_step_traced(&client, &step, &ctx).await;

        assert_eq!(t.request.method, "GET");
        assert_eq!(
            t.request.headers.get("x-token").map(String::as_str),
            Some("")
        ); // rendered empty
        assert_eq!(t.unbound_vars, vec!["missing".to_string()]);
        let resp = t.response.expect("response captured");
        assert_eq!(resp.status, 201);
        assert_eq!(resp.body, "pong-body");
        assert!(!resp.body_truncated);
        assert_eq!(resp.headers.get("x-trace").map(String::as_str), Some("yes"));
        assert!(t.error.is_none(), "{:?}", t.error);
        assert!(
            resp.download_ms.is_some(),
            "trace records download phase on success"
        );
    }

    #[tokio::test]
    async fn traced_step_reports_connection_error_with_request_kept() {
        let step = HttpStep {
            id: "01HX0000000000000000000003".into(),
            name: "down".into(),
            request: Request {
                method: HttpMethod::Get,
                url: "http://127.0.0.1:1/nope".into(), // refused fast
                headers: BTreeMap::new(),
                body: None,
                disabled: DisabledRows::default(),
            },
            assert: vec![],
            extract: vec![],
            timeout_seconds: None,
            think_time: None,
            response_charset: None,
            failure_fields: None,
        };
        let vars = BTreeMap::new();
        let env = empty_env();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let client = VuClient::new(crate::scenario::CookieJarMode::Off).unwrap();
        let t = execute_step_traced(&client, &step, &ctx).await;
        assert!(t.response.is_none());
        assert!(t.error.is_some());
        assert_eq!(t.request.url, "http://127.0.0.1:1/nope"); // request still captured
    }

    #[tokio::test]
    async fn traced_step_dedups_nonconsecutive_unbound_vars() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/p"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;

        // {{a}} appears in the url, then {{b}} in a header, then {{a}} again in
        // another header — non-consecutive accumulation order [a, b, a].
        let mut headers = BTreeMap::new();
        headers.insert("h1".to_string(), "{{b}}".to_string());
        headers.insert("h2".to_string(), "{{a}}".to_string());
        let step = HttpStep {
            id: "01HX0000000000000000000005".into(),
            name: "dup".into(),
            request: Request {
                method: HttpMethod::Get,
                url: format!("{}/p?x={{{{a}}}}", server.uri()),
                headers,
                body: None,
                disabled: DisabledRows::default(),
            },
            assert: vec![],
            extract: vec![],
            timeout_seconds: None,
            think_time: None,
            response_charset: None,
            failure_fields: None,
        };
        let vars = BTreeMap::new();
        let env = empty_env();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let client = VuClient::new(crate::scenario::CookieJarMode::Off).unwrap();
        let t = execute_step_traced(&client, &step, &ctx).await;
        // "a" must appear exactly once despite rendering in url + h2.
        assert_eq!(
            t.unbound_vars.iter().filter(|n| *n == "a").count(),
            1,
            "got {:?}",
            t.unbound_vars
        );
        let mut sorted = t.unbound_vars.clone();
        sorted.sort();
        assert_eq!(sorted, vec!["a".to_string(), "b".to_string()]);
    }

    #[test]
    fn json_cast_num_and_bool_coerce() {
        let vars: BTreeMap<String, String> =
            [("age".into(), "30".into()), ("vip".into(), "true".into())]
                .into_iter()
                .collect();
        let env = BTreeMap::new();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let input = serde_json::json!({ "age": "{{age:num}}", "vip": "{{vip:bool}}" });
        let out = render_json_value(&input, &ctx).unwrap();
        assert_eq!(out, serde_json::json!({ "age": 30, "vip": true }));
    }

    #[test]
    fn json_cast_str_and_no_cast_stay_string() {
        let vars: BTreeMap<String, String> = [
            ("zip".into(), "01234".into()),
            ("name".into(), "Lee".into()),
        ]
        .into_iter()
        .collect();
        let env = BTreeMap::new();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let input = serde_json::json!({ "zip": "{{zip:str}}", "name": "{{name}}" });
        let out = render_json_value(&input, &ctx).unwrap();
        assert_eq!(out, serde_json::json!({ "zip": "01234", "name": "Lee" }));
    }

    #[test]
    fn json_cast_failure_errors_strict() {
        let vars: BTreeMap<String, String> = [("age".into(), "abc".into())].into_iter().collect();
        let env = BTreeMap::new();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let input = serde_json::json!({ "age": "{{age:num}}" });
        assert!(matches!(
            render_json_value(&input, &ctx),
            Err(EngineError::CastFailed { .. })
        ));
    }

    #[test]
    fn json_cast_leading_zero_to_num_fails() {
        let vars: BTreeMap<String, String> = [("zip".into(), "01234".into())].into_iter().collect();
        let env = BTreeMap::new();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let input = serde_json::json!({ "zip": "{{zip:num}}" });
        assert!(matches!(
            render_json_value(&input, &ctx),
            Err(EngineError::CastFailed { .. })
        ));
    }

    #[test]
    fn json_mixed_leaf_cast_is_unknown_var() {
        // 혼합 leaf는 캐스트 미발동 → 일반 문자열 경로 → render가 "age:num" 변수를 못 찾음.
        let vars = BTreeMap::new();
        let env = BTreeMap::new();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let input = serde_json::json!({ "msg": "no {{age:num}} here" });
        assert!(matches!(
            render_json_value(&input, &ctx),
            Err(EngineError::UnknownVar(_))
        ));
    }

    #[test]
    fn json_without_casts_is_byte_identical() {
        // 하위호환 불변식: 캐스트 토큰이 없으면 8a 동작 그대로(문자열 leaf 치환, 타입 보존).
        let vars: BTreeMap<String, String> = [("n".into(), "Lee".into())].into_iter().collect();
        let env = BTreeMap::new();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let input = serde_json::json!({ "s": "hi {{n}}", "k": 7, "b": false, "z": null });
        let out = render_json_value(&input, &ctx).unwrap();
        assert_eq!(
            out,
            serde_json::json!({ "s": "hi Lee", "k": 7, "b": false, "z": null })
        );
    }

    #[test]
    fn json_cast_str_on_missing_var_still_errors_strict() {
        // :str도 bare 토큰을 strict render → 미바인딩이면 coerce 전에 UnknownVar.
        let vars = BTreeMap::new();
        let env = BTreeMap::new();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let input = serde_json::json!({ "zip": "{{zip:str}}" });
        assert!(matches!(
            render_json_value(&input, &ctx),
            Err(EngineError::UnknownVar(_))
        ));
    }

    #[test]
    fn json_cast_env_and_system_tokens() {
        let vars: BTreeMap<String, String> = BTreeMap::new();
        let env: BTreeMap<String, String> = [("PORT".into(), "5000".into())].into_iter().collect();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 7,
            iter_id: 0,
            loop_index: None,
        };
        let input = serde_json::json!({ "port": "${PORT:num}", "uid": "${vu_id:num}" });
        let out = render_json_value(&input, &ctx).unwrap();
        assert_eq!(out, serde_json::json!({ "port": 5000, "uid": 7 }));
    }

    #[test]
    fn json_cast_json_parses_object_and_null() {
        let vars: BTreeMap<String, String> = [
            ("obj".into(), r#"{"a":1,"b":[2,3]}"#.into()),
            ("z".into(), "null".into()),
        ]
        .into_iter()
        .collect();
        let env = BTreeMap::new();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let input = serde_json::json!({ "o": "{{obj:json}}", "n": "{{z:json}}" });
        let out = render_json_value(&input, &ctx).unwrap();
        assert_eq!(
            out,
            serde_json::json!({ "o": {"a":1,"b":[2,3]}, "n": null })
        );
    }

    #[test]
    fn json_cast_json_failure_errors_strict() {
        let vars: BTreeMap<String, String> = [("x".into(), "abc".into())].into_iter().collect();
        let env = BTreeMap::new();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let input = serde_json::json!({ "x": "{{x:json}}" });
        assert!(matches!(
            render_json_value(&input, &ctx),
            Err(EngineError::CastFailed { .. })
        ));
    }

    #[test]
    fn json_cast_json_trace_falls_back_to_string() {
        let vars: BTreeMap<String, String> = [("x".into(), "abc".into())].into_iter().collect();
        let env = BTreeMap::new();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let input = serde_json::json!({ "x": "{{x:json}}" });
        let mut unbound = Vec::new();
        let out = render_json_collecting(&input, &ctx, &mut unbound);
        // trace는 lenient → coerce 실패 시 원문 문자열 보존(Err 없음).
        assert_eq!(out, serde_json::json!({ "x": "abc" }));
    }

    #[test]
    fn json_cast_json_does_not_leak_to_siblings() {
        // R9: `:json`은 그 leaf 하나만 파싱된 값으로 치환 — 형제 키로 새지 않는다.
        let vars: BTreeMap<String, String> = [("x".into(), r#"{"injected":true}"#.into())]
            .into_iter()
            .collect();
        let env = BTreeMap::new();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let input = serde_json::json!({ "evil": "{{x:json}}", "sibling": "safe", "n": 1 });
        let out = render_json_value(&input, &ctx).unwrap();
        assert_eq!(
            out,
            serde_json::json!({ "evil": {"injected":true}, "sibling": "safe", "n": 1 })
        );
    }

    #[test]
    fn trace_json_cast_coerces_and_keeps_string_on_failure() {
        let vars: BTreeMap<String, String> =
            [("age".into(), "30".into()), ("bad".into(), "abc".into())]
                .into_iter()
                .collect();
        let env = BTreeMap::new();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let input = serde_json::json!({ "age": "{{age:num}}", "bad": "{{bad:num}}" });
        let mut unbound = Vec::new();
        let out = render_json_collecting(&input, &ctx, &mut unbound);
        // 성공한 캐스트는 number, 실패한 캐스트는 렌더된 문자열 유지(Err 없음).
        assert_eq!(out, serde_json::json!({ "age": 30, "bad": "abc" }));
    }

    #[test]
    fn render_json_value_recurses_objects_and_arrays_preserving_types() {
        let mut vars = BTreeMap::new();
        vars.insert("name".to_string(), "alice".to_string());
        vars.insert("tag".to_string(), "vip".to_string());
        let env = empty_env();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let input = serde_json::json!({
            "outer": { "user": "{{name}}", "age": 30, "active": true, "note": null },
            "tags": ["{{tag}}", "static", 7]
        });
        let out = render_json_value(&input, &ctx).unwrap();
        assert_eq!(
            out,
            serde_json::json!({
                "outer": { "user": "alice", "age": 30, "active": true, "note": null },
                "tags": ["vip", "static", 7]
            })
        );
    }

    #[tokio::test]
    async fn disabled_header_and_form_rows_are_not_sent() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/submit"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;

        let mut headers = BTreeMap::new();
        headers.insert("X-Active".to_string(), "on".to_string());
        let mut disabled_headers = BTreeMap::new();
        disabled_headers.insert("X-Disabled".to_string(), "off".to_string());
        let mut form = BTreeMap::new();
        form.insert("keep".to_string(), "1".to_string());
        let mut disabled_form = BTreeMap::new();
        disabled_form.insert("skip".to_string(), "2".to_string());

        let step = HttpStep {
            id: "01HX0000000000000000000099".into(),
            name: "submit".into(),
            request: Request {
                method: HttpMethod::Post,
                url: format!("{}/submit", server.uri()),
                headers,
                body: Some(Body::Form(form)),
                disabled: DisabledRows {
                    headers: disabled_headers,
                    form: disabled_form,
                },
            },
            assert: vec![],
            extract: vec![],
            timeout_seconds: None,
            think_time: None,
            response_charset: None,
            failure_fields: None,
        };
        let vars = BTreeMap::new();
        let env = empty_env();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let client = VuClient::new(crate::scenario::CookieJarMode::Off).unwrap();
        let outcome = execute_step(&client, &step, &ctx).await.unwrap();
        assert_eq!(outcome.status, 200);

        let reqs = server.received_requests().await.unwrap();
        assert_eq!(reqs.len(), 1);
        let req = &reqs[0];
        assert!(
            req.headers.get("x-disabled").is_none(),
            "disabled header must not be sent"
        );
        assert_eq!(
            req.headers.get("x-active").map(|v| v.to_str().unwrap()),
            Some("on"),
        );
        let body = String::from_utf8_lossy(&req.body);
        assert!(body.contains("keep=1"), "active form field present: {body}");
        assert!(
            !body.contains("skip"),
            "disabled form field must not be sent: {body}"
        );
    }

    #[tokio::test]
    async fn traced_body_under_cap_is_not_truncated() {
        // 17 KiB ASCII — old 16 KiB cap WOULD truncate (RED), 1 MiB cap does not.
        let big = "a".repeat(17 * 1024);
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/big"))
            .respond_with(ResponseTemplate::new(200).set_body_string(big.clone()))
            .mount(&server)
            .await;
        let step = HttpStep {
            id: "01HX0000000000000000000021".into(),
            name: "big".into(),
            request: Request {
                method: HttpMethod::Get,
                url: format!("{}/big", server.uri()),
                headers: BTreeMap::new(),
                body: None,
                disabled: DisabledRows::default(),
            },
            assert: vec![],
            extract: vec![],
            timeout_seconds: None,
            think_time: None,
            response_charset: None,
            failure_fields: None,
        };
        let vars = BTreeMap::new();
        let env = empty_env();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let client = VuClient::new(crate::scenario::CookieJarMode::Off).unwrap();
        let t = execute_step_traced(&client, &step, &ctx).await;
        let resp = t.response.expect("response captured");
        assert!(!resp.body_truncated, "17 KiB must fit under the 1 MiB cap");
        assert_eq!(resp.body.len(), 17 * 1024);
    }

    #[tokio::test]
    async fn execute_step_measures_download_on_success() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/dl"))
            .respond_with(ResponseTemplate::new(200).set_body_string("x".repeat(2048)))
            .mount(&server)
            .await;
        let step = HttpStep {
            id: "01HX0000000000000000000041".into(),
            name: "dl".into(),
            request: Request {
                method: HttpMethod::Get,
                url: format!("{}/dl", server.uri()),
                headers: BTreeMap::new(),
                body: None,
                disabled: DisabledRows::default(),
            },
            assert: vec![],
            extract: vec![],
            timeout_seconds: None,
            think_time: None,
            response_charset: None,
            failure_fields: None,
        };
        let vars = BTreeMap::new();
        let env = empty_env();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let client = VuClient::new(crate::scenario::CookieJarMode::Off).unwrap();
        let outcome = execute_step(&client, &step, &ctx).await.unwrap();
        assert_eq!(outcome.status, 200);
        assert!(
            outcome.download.is_some(),
            "download phase measured on success"
        );
    }

    #[tokio::test]
    async fn execute_step_no_download_on_connection_error() {
        let step = HttpStep {
            id: "01HX0000000000000000000042".into(),
            name: "down".into(),
            request: Request {
                method: HttpMethod::Get,
                url: "http://127.0.0.1:1/nope".into(), // refused fast — never reaches body
                headers: BTreeMap::new(),
                body: None,
                disabled: DisabledRows::default(),
            },
            assert: vec![],
            extract: vec![],
            timeout_seconds: None,
            think_time: None,
            response_charset: None,
            failure_fields: None,
        };
        let vars = BTreeMap::new();
        let env = empty_env();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let client = VuClient::new(crate::scenario::CookieJarMode::Off).unwrap();
        let outcome = execute_step(&client, &step, &ctx).await.unwrap();
        assert_eq!(outcome.status, 0);
        assert!(
            outcome.download.is_none(),
            "no download phase on transport failure"
        );
    }

    #[tokio::test]
    async fn execute_step_measures_connect_on_first_request_only_when_measuring() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/c"))
            .respond_with(ResponseTemplate::new(200).set_body_string("ok"))
            .mount(&server)
            .await;
        let step = HttpStep {
            id: "01HX0000000000000000000050".into(),
            name: "c".into(),
            request: Request {
                method: HttpMethod::Get,
                url: format!("{}/c", server.uri()),
                headers: BTreeMap::new(),
                body: None,
                disabled: DisabledRows::default(),
            },
            assert: vec![],
            extract: vec![],
            timeout_seconds: None,
            think_time: None,
            response_charset: None,
            failure_fields: None,
        };
        let vars = BTreeMap::new();
        let env = empty_env();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };

        // measure on: first request opens a connection (connect Some), second reuses it (connect None).
        let client = VuClient::with_timeout(
            crate::scenario::CookieJarMode::Off,
            std::time::Duration::from_secs(30),
            true,
            None,
        )
        .unwrap();
        let first = execute_step(&client, &step, &ctx).await.unwrap();
        let second = execute_step(&client, &step, &ctx).await.unwrap();
        assert!(first.connect.is_some(), "first request pays connect cost");
        assert!(first.wait.is_some(), "wait measured whenever measuring");
        assert!(
            second.connect.is_none(),
            "reused connection has no connect cost"
        );
        assert!(second.wait.is_some(), "wait still measured on reuse");

        // measure off: no phase timing at all (byte-identical path).
        let plain = VuClient::with_timeout(
            crate::scenario::CookieJarMode::Off,
            std::time::Duration::from_secs(30),
            false,
            None,
        )
        .unwrap();
        let o = execute_step(&plain, &step, &ctx).await.unwrap();
        assert!(o.connect.is_none() && o.dns.is_none() && o.wait.is_none());
    }

    #[tokio::test]
    async fn traced_body_over_cap_is_truncated() {
        // cap + 1 KiB ASCII — must truncate at the cap, byte-length robust to U+FFFD.
        let big = "a".repeat(MAX_TRACE_BODY_BYTES + 1024);
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/huge"))
            .respond_with(ResponseTemplate::new(200).set_body_string(big))
            .mount(&server)
            .await;
        let step = HttpStep {
            id: "01HX0000000000000000000022".into(),
            name: "huge".into(),
            request: Request {
                method: HttpMethod::Get,
                url: format!("{}/huge", server.uri()),
                headers: BTreeMap::new(),
                body: None,
                disabled: DisabledRows::default(),
            },
            assert: vec![],
            extract: vec![],
            timeout_seconds: None,
            think_time: None,
            response_charset: None,
            failure_fields: None,
        };
        let vars = BTreeMap::new();
        let env = empty_env();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let client = VuClient::new(crate::scenario::CookieJarMode::Off).unwrap();
        let t = execute_step_traced(&client, &step, &ctx).await;
        let resp = t.response.expect("response captured");
        assert!(resp.body_truncated, "body over cap must be truncated");
        // from_utf8_lossy can add a U+FFFD (3 bytes) at the boundary → not strict ==.
        assert!(resp.body.len() <= MAX_TRACE_BODY_BYTES + 2);
    }

    /// 미리 실행 화면 글자(A3): `body`(바이트)를 `content_type`으로 돌려주는 응답기에 GET 하나를 trace.
    async fn trace_raw(body: Vec<u8>, content_type: &str) -> TracedResponse {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/raw"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(body, content_type))
            .mount(&server)
            .await;
        let step = HttpStep {
            id: "01HX0000000000000000000023".into(),
            name: "raw".into(),
            request: Request {
                method: HttpMethod::Get,
                url: format!("{}/raw", server.uri()),
                headers: BTreeMap::new(),
                body: None,
                disabled: DisabledRows::default(),
            },
            assert: vec![],
            extract: vec![],
            timeout_seconds: None,
            think_time: None,
            response_charset: None,
            failure_fields: None,
        };
        let vars = BTreeMap::new();
        let env = empty_env();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let client = VuClient::new(crate::scenario::CookieJarMode::Off).unwrap();
        execute_step_traced(&client, &step, &ctx)
            .await
            .response
            .expect("response captured")
    }

    /// Tomcat식 `charset=ISO-8859-1` + 1 MiB를 넘는 올바른 UTF-8 한글, 1 MiB 경계가 3바이트 글자 가운데:
    /// 전체가 올바른 UTF-8이라 UTF-8로 고르고, 앞 1 MiB를 지금 식으로 풀어 끝에만 U+FFFD 하나.
    #[tokio::test]
    async fn trace_utf8_over_cap_with_latin1_header_stays_utf8() {
        // 349,526 × 3 = 1,048,578바이트 > 1 MiB + 1. 1 MiB 경계 = 349,526째 글자의 첫 바이트 뒤.
        let n = MAX_TRACE_BODY_BYTES / 3 + 1;
        assert_ne!(MAX_TRACE_BODY_BYTES % 3, 0, "경계가 글자 가운데여야 한다");
        let big = "가".repeat(n);
        assert!(big.len() > MAX_TRACE_BODY_BYTES + 1);
        let resp = trace_raw(big.into_bytes(), "text/html; charset=ISO-8859-1").await;
        assert!(resp.body_truncated);
        let full = MAX_TRACE_BODY_BYTES / 3;
        let want = format!("{}\u{FFFD}", "가".repeat(full));
        assert_eq!(resp.body.chars().filter(|&c| c == '\u{FFFD}').count(), 1);
        assert!(
            resp.body == want,
            "앞 {full}자는 모두 「가」, 끝에만 U+FFFD"
        );
    }

    /// 1 MiB 이하 EUC-KR 본문이 풀면 1 MiB를 넘어도 화면 글자는 전부, `body_truncated` 거짓
    /// (모니터가 `body_truncated`를 「응답 본문이 너무 큼」으로 쓴다).
    #[tokio::test]
    async fn trace_euc_kr_under_cap_not_truncated() {
        let text = "가".repeat(400_000);
        let bytes = encoding_rs::EUC_KR.encode(&text).0.into_owned();
        assert_eq!(bytes.len(), 800_000);
        let resp = trace_raw(bytes, "text/html; charset=euc-kr").await;
        assert!(!resp.body_truncated);
        assert_eq!(resp.body.len(), 1_200_000);
        assert!(resp.body == text, "「가」 400,000자 전부");
    }

    // ---- 본문 JSON 읽기 횟수 (body-check R6 「JSON 한 번」, 본문 줄 없으면 옛 길) ----

    fn reset_parse_counts() {
        crate::extract::BODY_JSON_PARSES.with(|c| c.set(0));
        crate::extract::JUDGE_BODY_CALLS.with(|c| c.set(0));
    }

    /// (본문 JSON을 읽은 횟수, 본문 검사 판정기에 들어간 횟수) — 이 스레드에서.
    fn parse_counts() -> (usize, usize) {
        (
            crate::extract::BODY_JSON_PARSES.with(|c| c.get()),
            crate::extract::JUDGE_BODY_CALLS.with(|c| c.get()),
        )
    }

    fn body_line(path: &str, value: &str) -> Assertion {
        Assertion::Body(crate::checks::BodyCheck::new(
            crate::checks::BodyCheckSpec {
                path: Some(path.into()),
                op: crate::checks::CheckOp::Eq,
                value: Some(crate::checks::CheckValue::One(value.into())),
                ignore_case: false,
                trim: false,
            },
        ))
    }

    /// (본문 줄, 상태 코드) → (부하 경로 횟수, trace 경로 횟수). `#[tokio::test]`는 현재 스레드
    /// 런타임이라 실행이 모두 이 스레드에서 돌아 스레드별 수가 빠지지 않는다.
    async fn parse_counts_for(
        asserts: Vec<Assertion>,
        status: u16,
    ) -> ((usize, usize), (usize, usize)) {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/j"))
            .respond_with(
                ResponseTemplate::new(status).set_body_string(r#"{"code":"OK","orderId":"A-1"}"#),
            )
            .mount(&server)
            .await;
        let step = lenient_step(format!("{}/j", server.uri()), asserts);
        let vars = BTreeMap::new();
        let env = empty_env();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let client = VuClient::new(crate::scenario::CookieJarMode::Off).unwrap();
        reset_parse_counts();
        let outcome = execute_step_with(&client, &step, &ctx, ExtractMode::Strict)
            .await
            .unwrap();
        let load = parse_counts();
        reset_parse_counts();
        let trace = execute_step_traced_with(&client, &step, &ctx, ExtractMode::Strict).await;
        let traced = parse_counts();
        if status < 400 {
            assert!(outcome.error.is_none(), "{:?}", outcome.error);
            assert!(trace.error.is_none(), "{:?}", trace.error);
            assert_eq!(
                outcome.extracted.get("orderId").map(String::as_str),
                Some("A-1")
            );
        } else {
            assert!(outcome.error.is_some() && trace.error.is_some());
        }
        (load, traced)
    }

    #[tokio::test]
    async fn no_body_lines_keeps_the_unseeded_extract_path() {
        // 본문 줄 없음 + 본문 추출 2개: 추출이 제 길로 한 번 읽고, 판정기에는 들어가지 않는다
        // (`executor.rs`의 `step.body_checks().next().is_some()` 가드).
        let (load, trace) = parse_counts_for(vec![], 200).await;
        assert_eq!(load, (1, 0), "부하 경로");
        assert_eq!(trace, (1, 0), "trace 경로");
    }

    #[tokio::test]
    async fn body_lines_and_extracts_read_json_once() {
        // 본문 줄 2개 + 본문 추출 2개: 판정기가 한 번 읽고 추출은 그 값을 넘겨받는다(R6).
        let lines = vec![body_line("$.code", "OK"), body_line("$.orderId", "A-1")];
        let (load, trace) = parse_counts_for(lines, 200).await;
        assert_eq!(load, (1, 1), "부하 경로");
        assert_eq!(trace, (1, 1), "trace 경로");
    }

    #[tokio::test]
    async fn status_failure_skips_body_lines_and_parsing() {
        let (load, trace) = parse_counts_for(vec![body_line("$.code", "OK")], 500).await;
        assert_eq!(load, (0, 0), "부하 경로");
        assert_eq!(trace, (0, 0), "trace 경로");
    }

    // ---- 실패 응답 칸의 파싱 횟수 (body-check B1, spec R2 표) ----

    /// (바이트 JSON, 글자 풀기, 푼 JSON) — 이 스레드에서.
    type Counts3 = (usize, usize, usize);

    fn reset_counts3() {
        crate::extract::BODY_JSON_PARSES.with(|c| c.set(0));
        crate::charset::BODY_DECODES.with(|c| c.set(0));
        crate::json_unwrap::DECODED_JSON_PARSES.with(|c| c.set(0));
    }

    fn counts3() -> Counts3 {
        (
            crate::extract::BODY_JSON_PARSES.with(|c| c.get()),
            crate::charset::BODY_DECODES.with(|c| c.get()),
            crate::json_unwrap::DECODED_JSON_PARSES.with(|c| c.get()),
        )
    }

    /// 인코딩 열(spec R2 표).
    #[derive(Clone, Copy, Debug)]
    enum Enc {
        /// 올바른 UTF-8 본문, 지정 없음.
        Utf8,
        /// EUC-KR 바이트 + `charset=euc-kr` 헤더, 지정 없음.
        AutoNonUtf8,
        /// EUC-KR 바이트 + `response_charset: euc-kr`.
        EucKr,
    }

    /// 실패 갈래(spec R2 표의 줄).
    #[derive(Clone, Copy, Debug)]
    enum Row {
        Success,
        BodyCheckReadJson,
        BodyCheckNoJson,
        Status,
        Extract,
        NoBody,
    }

    const FF_BODY: &str = r#"{"code":"E1","message":"오류"}"#;

    fn path_eq(path: &str, value: &str) -> Assertion {
        body_line(path, value)
    }

    fn whole_contains(value: &str) -> Assertion {
        Assertion::Body(crate::checks::BodyCheck::new(
            crate::checks::BodyCheckSpec {
                path: None,
                op: crate::checks::CheckOp::Contains,
                value: Some(crate::checks::CheckValue::One(value.into())),
                ignore_case: false,
                trim: false,
            },
        ))
    }

    fn fields() -> crate::failure_fields::FailureFields {
        use crate::failure_fields::{FailureFields, FailureFieldsSpec, FieldSource};
        FailureFields::new(FailureFieldsSpec {
            code: FieldSource::JsonPath("$.code".into()),
            message: Some(FieldSource::JsonPath("$.message".into())),
        })
    }

    /// 한 사례를 칸 있는 스텝·없는 스텝으로 한 번씩 보내 (칸 있음 결과, 칸 있음 셈, 칸 없음 셈).
    async fn ff_counts(row: Row, enc: Enc) -> (ExecOutcome, Counts3, Counts3) {
        let bytes = match enc {
            Enc::Utf8 => FF_BODY.as_bytes().to_vec(),
            Enc::AutoNonUtf8 | Enc::EucKr => encoding_rs::EUC_KR.encode(FF_BODY).0.into_owned(),
        };
        assert_eq!(
            std::str::from_utf8(&bytes).is_ok(),
            matches!(enc, Enc::Utf8),
            "{enc:?}"
        );
        let content_type = match enc {
            Enc::AutoNonUtf8 => "application/json; charset=euc-kr",
            Enc::Utf8 | Enc::EucKr => "application/json",
        };
        let status = if matches!(row, Row::Status) { 500 } else { 200 };
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/ff"))
            .respond_with(ResponseTemplate::new(status).set_body_raw(bytes, content_type))
            .mount(&server)
            .await;
        let url = match row {
            Row::NoBody => {
                let port = {
                    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
                    l.local_addr().unwrap().port()
                };
                format!("http://127.0.0.1:{port}/ff")
            }
            _ => format!("{}/ff", server.uri()),
        };
        let assert = match row {
            Row::BodyCheckReadJson => vec![path_eq("$.code", "0000")],
            Row::BodyCheckNoJson => vec![whole_contains("ZZZ"), path_eq("$.code", "E1")],
            _ => vec![path_eq("$.code", "E1")],
        };
        let extract = match row {
            Row::Extract => vec![Extract::Body {
                decode: None,
                claim: None,
                var: "v".into(),
                path: "$.nope".into(),
                default: None,
            }],
            _ => vec![],
        };
        let mut step = HttpStep {
            id: "01HX0000000000000000000031".into(),
            name: "ff".into(),
            request: Request {
                method: HttpMethod::Get,
                url,
                headers: BTreeMap::new(),
                body: None,
                disabled: DisabledRows::default(),
            },
            assert,
            extract,
            timeout_seconds: None,
            think_time: None,
            response_charset: matches!(enc, Enc::EucKr).then_some(charset::ResponseCharset::EucKr),
            failure_fields: None,
        };
        let vars = BTreeMap::new();
        let env = empty_env();
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let client = VuClient::new(crate::scenario::CookieJarMode::Off).unwrap();
        reset_counts3();
        let plain = execute_step_with(&client, &step, &ctx, ExtractMode::Strict)
            .await
            .unwrap();
        let without = counts3();
        step.failure_fields = Some(fields());
        reset_counts3();
        let with = execute_step_with(&client, &step, &ctx, ExtractMode::Strict)
            .await
            .unwrap();
        let with_counts = counts3();
        assert_eq!(plain.error_class, with.error_class, "{row:?} {enc:?}");
        assert!(plain.failure_body.is_none(), "칸 없는 스텝 {row:?} {enc:?}");
        (with, with_counts, without)
    }

    #[tokio::test]
    async fn success_parse_counts_unchanged() {
        for enc in [Enc::Utf8, Enc::AutoNonUtf8, Enc::EucKr] {
            let (o, with, without) = ff_counts(Row::Success, enc).await;
            assert_eq!(o.error, None, "{enc:?}");
            assert!(o.failure_body.is_none(), "{enc:?}");
            assert_eq!(with, without, "성공 경로 불변 {enc:?}");
        }
    }

    #[tokio::test]
    async fn parse_counts_follow_table() {
        use crate::failure_fields::FailureBody;
        // spec R2 표: (바이트 JSON, 풀기, 푼 JSON) — 「본문 검사 + 칸」 − 「본문 검사만」.
        const Z: Counts3 = (0, 0, 0);
        const BYTES: Counts3 = (1, 0, 0);
        const DEC: Counts3 = (0, 1, 1);
        const ALL: Counts3 = (1, 1, 1);
        let table: [(Row, [Counts3; 3]); 6] = [
            (Row::Success, [Z, Z, Z]),
            (Row::BodyCheckReadJson, [Z, DEC, DEC]),
            (Row::BodyCheckNoJson, [BYTES, ALL, DEC]),
            (Row::Status, [BYTES, ALL, DEC]),
            (Row::Extract, [BYTES, ALL, DEC]),
            (Row::NoBody, [Z, Z, Z]),
        ];
        let want_class = |row: Row| match row {
            Row::Success => None,
            Row::BodyCheckReadJson | Row::BodyCheckNoJson => Some(ErrorClass::BodyCheck),
            Row::Status => Some(ErrorClass::HttpStatus),
            Row::Extract => Some(ErrorClass::Extract),
            Row::NoBody => Some(ErrorClass::Send),
        };
        for (row, cells) in table {
            for (enc, want) in [Enc::Utf8, Enc::AutoNonUtf8, Enc::EucKr]
                .into_iter()
                .zip(cells)
            {
                let (o, with, without) = ff_counts(row, enc).await;
                assert_eq!(o.error_class, want_class(row), "{row:?} {enc:?}");
                let diff = (with.0 - without.0, with.1 - without.1, with.2 - without.2);
                assert_eq!(
                    diff, want,
                    "{row:?} {enc:?} (칸 있음 {with:?}, 없음 {without:?})"
                );
                // 읽은 값도 맞다 — 한글 메시지까지 바르게 푼다.
                match (row, o.failure_body.as_deref()) {
                    (Row::Success, None) => {}
                    (Row::NoBody, Some(FailureBody::NoBody)) => {}
                    (_, Some(FailureBody::Json(v))) => assert_eq!(
                        v,
                        &serde_json::json!({"code": "E1", "message": "오류"}),
                        "{row:?} {enc:?}"
                    ),
                    (_, other) => panic!("{row:?} {enc:?}: {other:?}"),
                }
            }
        }
    }
}
