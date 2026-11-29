use std::fmt;
use std::io::{Read, Write};
use std::time::Duration;

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use reqwest::header::{AUTHORIZATION, HeaderValue};
use serde::{Deserialize, Serialize};

pub const MAX_BODY_BYTES: usize = 8 * 1024 * 1024;
pub const DOMAIN_LIST_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_TOKEN_CHARS: usize = 4096;

/// 성공하면 끝의 "/"를 뗀 정규화 주소("http://10.0.0.10:7900").
pub fn validate_base_url(raw: &str) -> Result<String, String> {
    let url = reqwest::Url::parse(raw).map_err(|_| "주소 형식이 올바르지 않습니다".to_string())?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return Err("주소는 http:// 또는 https://로 시작해야 합니다".into());
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err("주소에 호스트가 없습니다".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("주소에 사용자 정보를 넣을 수 없습니다".into());
    }
    if url.path() != "/" || url.query().is_some() || url.fragment().is_some() {
        return Err("주소는 경로·쿼리·조각 없이 호스트와 포트만 적어야 합니다".into());
    }
    Ok(url.origin().ascii_serialization())
}

pub fn validate_token(raw: &str) -> Result<(), String> {
    let n = raw.chars().count();
    if n == 0 || n > MAX_TOKEN_CHARS {
        return Err(format!("토큰은 1–{MAX_TOKEN_CHARS}자여야 합니다"));
    }
    if !raw.chars().all(|c| ('\u{20}'..='\u{7E}').contains(&c)) {
        return Err("토큰에는 영문·숫자·기호와 공백만 쓸 수 있습니다".into());
    }
    if bare_token(raw).is_empty() {
        return Err("토큰을 적어 주세요(「Bearer」는 적지 않아도 됩니다)".into());
    }
    Ok(())
}

/// 앞뒤 공백과, 같이 붙여 넣은 맨 앞 「Bearer 」(대소문자 무관)를 뗀 토큰 글자.
fn bare_token(raw: &str) -> &str {
    let t = raw.trim_matches(' ');
    match t.get(..6) {
        Some(head) if head.eq_ignore_ascii_case("bearer") => {
            let rest = &t[6..];
            if rest.is_empty() || rest.starts_with(' ') {
                rest.trim_start_matches(' ')
            } else {
                t
            }
        }
        _ => t,
    }
}

/// `Authorization` 헤더 값. Jennifer Open API는 `Bearer <토큰>`을 받는다
/// (실제 Jennifer에서 토큰만 보내면 401 — v0.18.0 사용자 확인).
fn authorization_value(raw: &str) -> String {
    format!("Bearer {}", bare_token(raw))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchErrorKind {
    Timeout,
    Connect,
    HttpStatus(u16),
    BadBody,
}

impl FetchErrorKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Timeout => "timeout",
            Self::Connect => "connect",
            Self::HttpStatus(_) => "http_status",
            Self::BadBody => "bad_body",
        }
    }
}

/// 주소·토큰·원인 글자를 담지 않는다.
#[derive(Debug)]
pub struct FetchError {
    pub kind: FetchErrorKind,
}

impl FetchError {
    fn of(kind: FetchErrorKind) -> Self {
        Self { kind }
    }

    pub fn http_status(&self) -> Option<u16> {
        match self.kind {
            FetchErrorKind::HttpStatus(status) => Some(status),
            _ => None,
        }
    }
}

/// 2xx 응답: 받은 상태 코드와 본문 원문. `Debug`는 본문 대신 길이만 보인다.
pub struct Fetched {
    pub status: u16,
    pub body: Vec<u8>,
}

impl fmt::Debug for Fetched {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Fetched")
            .field("status", &self.status)
            .field("body_len", &self.body.len())
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DomainInfo {
    pub domain_id: i64,
    pub name: String,
    pub instances_total: u32,
    pub instances_live: u32,
}

/// JSON 객체이면서 `result` 배열을 가진 본문만 받는다(최상위 배열은 거절).
struct ResultField<T>(Vec<T>);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for ResultField<T> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V<T>(std::marker::PhantomData<T>);
        impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for V<T> {
            type Value = ResultField<T>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("`result` 배열을 가진 JSON 객체")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Self::Value, A::Error> {
                let mut found = None;
                while let Some(key) = map.next_key::<std::borrow::Cow<'de, str>>()? {
                    if key == "result" {
                        if found.is_some() {
                            return Err(serde::de::Error::duplicate_field("result"));
                        }
                        found = Some(map.next_value::<Vec<T>>()?);
                    } else {
                        map.next_value::<serde::de::IgnoredAny>()?;
                    }
                }
                found
                    .map(ResultField)
                    .ok_or_else(|| serde::de::Error::missing_field("result"))
            }
        }
        d.deserialize_map(V(std::marker::PhantomData))
    }
}

#[derive(Deserialize)]
struct RawDomain {
    #[serde(rename = "domainId")]
    domain_id: i64,
    name: String,
    #[serde(rename = "instanceCount")]
    instance_count: RawInstanceCount,
}

#[derive(Deserialize)]
struct RawInstanceCount {
    total: u32,
    live: u32,
}

pub struct JenniferClient {
    http: reqwest::Client,
    base_url: String,
    token: HeaderValue,
}

impl fmt::Debug for JenniferClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JenniferClient")
            .field("base_url", &"***")
            .field("token", &"***")
            .finish()
    }
}

impl JenniferClient {
    pub fn new(base_url: &str, token: &str) -> Result<Self, String> {
        let base_url = validate_base_url(base_url)?;
        validate_token(token)?;
        let mut token = HeaderValue::from_str(&authorization_value(token))
            .map_err(|_| "토큰에는 영문·숫자·기호와 공백만 쓸 수 있습니다".to_string())?;
        token.set_sensitive(true);
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .build()
            .map_err(|_| "HTTP 클라이언트를 만들지 못했습니다".to_string())?;
        Ok(Self {
            http,
            base_url,
            token,
        })
    }

    pub async fn list_domains(&self, timeout: Duration) -> Result<Vec<DomainInfo>, FetchError> {
        let fetched = self.get("/api/domain", timeout).await?;
        let list: ResultField<RawDomain> = serde_json::from_slice(&fetched.body)
            .map_err(|_| FetchError::of(FetchErrorKind::BadBody))?;
        Ok(list
            .0
            .into_iter()
            .map(|d| DomainInfo {
                domain_id: d.domain_id,
                name: d.name,
                instances_total: d.instance_count.total,
                instances_live: d.instance_count.live,
            })
            .collect())
    }

    /// 받은 상태 코드와 응답 본문 원문(검증: JSON 객체 + `result` 배열).
    pub async fn fetch_instances(
        &self,
        domain_id: i64,
        timeout: Duration,
    ) -> Result<Fetched, FetchError> {
        let fetched = self
            .get(
                &format!("/api/realtime/instance?domain_id={domain_id}"),
                timeout,
            )
            .await?;
        serde_json::from_slice::<ResultField<serde::de::IgnoredAny>>(&fetched.body)
            .map_err(|_| FetchError::of(FetchErrorKind::BadBody))?;
        Ok(fetched)
    }

    async fn get(&self, path_and_query: &str, timeout: Duration) -> Result<Fetched, FetchError> {
        let url = format!("{}{}", self.base_url, path_and_query);
        let fut = async {
            let mut resp = self
                .http
                .get(url)
                .header(AUTHORIZATION, self.token.clone())
                .send()
                .await
                .map_err(|e| {
                    FetchError::of(if e.is_timeout() {
                        FetchErrorKind::Timeout
                    } else {
                        FetchErrorKind::Connect
                    })
                })?;
            let status = resp.status();
            if !status.is_success() {
                return Err(FetchError::of(FetchErrorKind::HttpStatus(status.as_u16())));
            }
            let mut body = Vec::new();
            loop {
                match resp.chunk().await {
                    Ok(Some(chunk)) => {
                        if body.len() + chunk.len() > MAX_BODY_BYTES {
                            return Err(FetchError::of(FetchErrorKind::BadBody));
                        }
                        body.extend_from_slice(&chunk);
                    }
                    Ok(None) => {
                        return Ok(Fetched {
                            status: status.as_u16(),
                            body,
                        });
                    }
                    Err(e) => {
                        return Err(FetchError::of(if e.is_timeout() {
                            FetchErrorKind::Timeout
                        } else {
                            FetchErrorKind::BadBody
                        }));
                    }
                }
            }
        };
        tokio::time::timeout(timeout, fut)
            .await
            .unwrap_or_else(|_| Err(FetchError::of(FetchErrorKind::Timeout)))
    }
}

pub fn gzip(raw: &[u8]) -> Vec<u8> {
    let mut enc = GzEncoder::new(Vec::new(), Compression::new(6));
    enc.write_all(raw).expect("Vec 쓰기는 실패하지 않는다");
    enc.finish().expect("Vec 쓰기는 실패하지 않는다")
}

pub fn gunzip(gz: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::new();
    GzDecoder::new(gz).read_to_end(&mut out)?;
    Ok(out)
}

/// 풀어 놓은 크기가 `max`를 넘거나 gzip이 깨졌으면 `None`.
pub fn gunzip_capped(gz: &[u8], max: usize) -> Option<Vec<u8>> {
    let isize_hint = match gz.last_chunk::<4>() {
        Some(t) if gz.len() >= 18 && gz.starts_with(&[0x1f, 0x8b]) => {
            u32::from_le_bytes(*t) as usize
        }
        _ => 0,
    };
    let mut out = Vec::with_capacity(isize_hint.min(max).saturating_add(1));
    GzDecoder::new(gz)
        .take((max as u64).saturating_add(1))
        .read_to_end(&mut out)
        .ok()?;
    (out.len() <= max).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gunzip_capped_limits_output() {
        let gz = gzip(&[0u8; 100]);
        assert_eq!(gunzip_capped(&gz, 100).map(|v| v.len()), Some(100));
        assert_eq!(gunzip_capped(&gz, 99), None);
        assert_eq!(gunzip_capped(b"not gzip", 100), None);
        assert_eq!(gunzip_capped(&gz, usize::MAX).map(|v| v.len()), Some(100));
    }

    #[test]
    fn http_status_kind_carries_status() {
        let e = FetchError::of(FetchErrorKind::HttpStatus(503));
        assert_eq!(e.kind.as_str(), "http_status");
        assert_eq!(e.http_status(), Some(503));
        assert_eq!(FetchError::of(FetchErrorKind::Timeout).http_status(), None);
        assert_eq!(format!("{e:?}"), "FetchError { kind: HttpStatus(503) }");
    }

    #[test]
    fn base_url_ok() {
        assert_eq!(
            validate_base_url("http://10.0.0.10:7900").unwrap(),
            "http://10.0.0.10:7900"
        );
        assert_eq!(
            validate_base_url("https://jennifer.example/").unwrap(),
            "https://jennifer.example"
        );
    }

    #[test]
    fn base_url_rejects() {
        for raw in [
            "ftp://h",
            "http://",
            "http://h/path",
            "http://h?x=1",
            "http://h#f",
            "http://user:pw@h",
            "http://user@h",
            "http:user:pw@h",
            "h:7900",
            "",
        ] {
            assert!(validate_base_url(raw).is_err(), "{raw}");
        }
    }

    #[test]
    fn base_url_error_text_has_no_input() {
        let e = validate_base_url("http://user:SECRET@h").unwrap_err();
        assert!(!e.contains("SECRET"));
    }

    #[test]
    fn token_rules() {
        for ok in ["tok-test-1", "Bearer abc def"] {
            assert!(validate_token(ok).is_ok(), "{ok}");
        }
        assert!(validate_token(&"a".repeat(4096)).is_ok());
        for bad in ["", "a\nb", "a\rb", "a\tb", "토큰"] {
            assert!(validate_token(bad).is_err(), "{bad:?}");
        }
        assert!(validate_token(&"a".repeat(4097)).is_err());
        // 「Bearer 」만 적은 것은 토큰이 없는 것이다.
        for bad in ["Bearer", "Bearer ", "bearer   "] {
            assert!(validate_token(bad).is_err(), "{bad:?}");
        }
    }

    /// 나가는 헤더는 늘 `Bearer <토큰>` — 「Bearer 」를 같이 붙여 넣었어도 한 번만.
    #[test]
    fn authorization_value_adds_bearer_once() {
        for (raw, want) in [
            ("tok-test-1", "Bearer tok-test-1"),
            ("Bearer tok-test-1", "Bearer tok-test-1"),
            ("bearer tok-test-1", "Bearer tok-test-1"),
            ("BEARER   tok-test-1", "Bearer tok-test-1"),
            ("  tok-test-1  ", "Bearer tok-test-1"),
            // 「Bearer」로 시작하는 토큰 글자는 접두어가 아니다(뒤에 공백이 없다).
            ("Bearerabc", "Bearer Bearerabc"),
            ("abc def", "Bearer abc def"),
        ] {
            assert_eq!(authorization_value(raw), want, "{raw:?}");
        }
    }

    #[test]
    fn result_field_rejects_duplicate_and_non_array_result() {
        type R = ResultField<serde::de::IgnoredAny>;
        assert!(serde_json::from_slice::<R>(br#"{"result":[]}"#).is_ok());
        assert!(serde_json::from_slice::<R>(br#"{"x":1,"result":[1,2]}"#).is_ok());
        assert!(serde_json::from_slice::<R>(br#"{"result":{}}"#).is_err());
        assert!(serde_json::from_slice::<R>(br#"{}"#).is_err());
        let dup = serde_json::from_slice::<R>(br#"{"result":[],"result":[]}"#)
            .err()
            .expect("두 번째 result 키는 거절");
        assert!(
            dup.to_string().contains("duplicate field `result`"),
            "{dup}"
        );
    }
}
