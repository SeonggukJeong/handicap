//! 준비 스텝 결과 한 벌(bundle): 추출한 값 + 받은 `Set-Cookie`.
//!
//! 컨트롤러가 준비 스텝을 부하 전에 실행하고 이 벌을 부하기에 나눠 준다. 값·주소·헤더 글자는
//! 로그에 새면 안 되므로 `Debug`는 이름과 개수만 낸다.
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

use crate::executor::request_flow_refs;
use crate::scenario::{Scenario, Step};

/// 받은 `Set-Cookie` 하나: 받은 주소 + 헤더 값 그대로.
#[derive(Clone, PartialEq, Eq)]
pub struct SetCookie {
    pub url: String,
    pub header: Vec<u8>,
}

impl fmt::Debug for SetCookie {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SetCookie")
            .field("header_len", &self.header.len())
            .finish()
    }
}

/// 준비 한 번의 결과.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct SetupBundle {
    pub values: Arc<BTreeMap<String, String>>,
    pub cookies: Vec<SetCookie>,
}

impl fmt::Debug for SetupBundle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&String> = self.values.keys().collect();
        f.debug_struct("SetupBundle")
            .field("values", &names)
            .field("cookies", &self.cookies.len())
            .finish()
    }
}

impl SetupBundle {
    /// 값의 (이름 + 값) 바이트 + 쿠키 바이트.
    pub fn byte_len(&self) -> usize {
        let values: usize = self.values.iter().map(|(k, v)| k.len() + v.len()).sum();
        values + self.cookie_byte_len()
    }

    /// 쿠키의 (주소 + 헤더) 바이트 합.
    pub fn cookie_byte_len(&self) -> usize {
        self.cookies
            .iter()
            .map(|c| c.url.len() + c.header.len())
            .sum()
    }

    /// 서로 다른 쿠키 수 — 쿠키 통과 같은 기준인 (유효 도메인, 이름, `Path`)가 같으면 하나.
    /// 유효 도메인은 `Domain` 값이 비어 있지 않으면 그 값(소문자, 앞 `.` 하나 제거), 아니면
    /// 받은 주소의 호스트다. `Path`가 없거나 `/`로 시작하지 않으면 받은 주소 경로의 마지막 `/`
    /// 앞까지(없으면 `/`)를 쓴다. 쿠키 통이 거부할 쿠키도 센다.
    pub fn cookie_count(&self) -> usize {
        let mut seen: HashSet<(String, String, String)> = HashSet::new();
        for c in &self.cookies {
            seen.insert(cookie_identity(c));
        }
        seen.len()
    }
}

fn cookie_identity(c: &SetCookie) -> (String, String, String) {
    let (host, url_path) = match reqwest::Url::parse(&c.url) {
        Ok(u) => (
            u.host_str().unwrap_or("").to_ascii_lowercase(),
            u.path().to_string(),
        ),
        Err(_) => (String::new(), String::new()),
    };
    let text = String::from_utf8_lossy(&c.header);
    let mut parts = text.split(';');
    let name = parts
        .next()
        .map(|first| first.split('=').next().unwrap_or("").trim().to_string())
        .unwrap_or_default();
    let mut domain = String::new();
    let mut path: Option<String> = None;
    for attr in parts {
        // `=` 없는 속성과 빈 `Domain=`은 앞서 읽은 값을 지우지 않는다(cookie 크레이트 규칙).
        // 빈 `Path=`는 덮어쓴다.
        let Some((k, v)) = attr.split_once('=') else {
            continue;
        };
        let (k, v) = (k.trim(), v.trim());
        if k.eq_ignore_ascii_case("domain") {
            if !v.is_empty() {
                domain = v.strip_prefix('.').unwrap_or(v).to_ascii_lowercase();
            }
        } else if k.eq_ignore_ascii_case("path") {
            path = Some(v.to_string());
        }
    }
    let path = match path {
        Some(p) if p.starts_with('/') => p,
        _ => default_path(&url_path),
    };
    let domain = if domain.is_empty() { host } else { domain };
    (domain, name, path)
}

/// 쿠키 규칙의 기본 경로: 마지막 `/` 앞까지, 남는 것이 없으면 `/`.
fn default_path(url_path: &str) -> String {
    if !url_path.starts_with('/') {
        return "/".to_string();
    }
    match url_path.rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(i) => url_path[..i].to_string(),
    }
}

/// 준비 스텝이 `{{이름}}`으로 부르는 `candidates` 중, 그 스텝보다 앞선 준비 스텝이
/// 추출하는 이름을 뺀 합집합.
pub fn setup_used_names(scenario: &Scenario, candidates: &[String]) -> BTreeSet<String> {
    let index: HashMap<String, usize> = candidates
        .iter()
        .enumerate()
        .map(|(i, n)| (n.clone(), i))
        .collect();
    let dummy_env: BTreeMap<String, String> = candidates
        .iter()
        .map(|n| (n.clone(), String::new()))
        .collect();
    let mut extracted_before: BTreeSet<&str> = BTreeSet::new();
    let mut used = BTreeSet::new();
    for step in scenario.setup_steps() {
        let Step::Http(h) = step else { continue };
        for i in request_flow_refs(h, &dummy_env, &index) {
            let name = &candidates[i];
            if !extracted_before.contains(name.as_str()) {
                used.insert(name.clone());
            }
        }
        extracted_before.extend(h.extract.iter().map(|e| e.var()));
    }
    used
}

/// (준비 스텝이 추출하는 이름 ∪ `extra`) 중 본 스텝에 나오는 것. 본 스텝을 JSON 값으로 바꿔
/// 모든 글자 값에 이름이 부분 문자열로 들어 있는지로 가른다.
///
/// 본 스텝을 JSON으로 바꾸지 못하면 어느 이름이 쓰이는지 알 수 없어 오류를 돌려준다 —
/// 준비 안에서만 쓰는 값(CSRF 토큰·비밀번호)이 부하기로 가지 않아야 한다(D4).
pub fn names_kept_for_main(
    scenario: &Scenario,
    extra: &[String],
) -> Result<BTreeSet<String>, serde_json::Error> {
    names_kept_in(scenario, extra, serde_json::to_value(&scenario.steps))
}

fn names_kept_in(
    scenario: &Scenario,
    extra: &[String],
    main: Result<serde_json::Value, serde_json::Error>,
) -> Result<BTreeSet<String>, serde_json::Error> {
    let main = main?;
    let mut names: BTreeSet<&str> = extra.iter().map(String::as_str).collect();
    for step in scenario.setup_steps() {
        if let Step::Http(h) = step {
            names.extend(h.extract.iter().map(|e| e.var()));
        }
    }
    let mut texts: Vec<&str> = Vec::new();
    collect_strings(&main, &mut texts);
    Ok(names
        .into_iter()
        .filter(|n| texts.iter().any(|t| t.contains(n)))
        .map(str::to_string)
        .collect())
}

fn collect_strings<'a>(v: &'a serde_json::Value, out: &mut Vec<&'a str>) {
    match v {
        serde_json::Value::String(s) => out.push(s),
        serde_json::Value::Array(a) => a.iter().for_each(|x| collect_strings(x, out)),
        serde_json::Value::Object(m) => m.values().for_each(|x| collect_strings(x, out)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Deserialize)]
    struct Case {
        name: String,
        scenario_yaml: String,
        candidates: Vec<String>,
        used: Vec<String>,
    }

    #[test]
    fn used_names_match_shared_table() {
        let raw = include_str!("../../../testdata/setup_used_vars.json");
        let cases: Vec<Case> = serde_json::from_str(raw).unwrap();
        assert_eq!(cases.len(), 14);
        for c in cases {
            let sc = Scenario::from_yaml(&c.scenario_yaml).unwrap_or_else(|_| panic!("{}", c.name));
            let got: Vec<String> = setup_used_names(&sc, &c.candidates).into_iter().collect();
            assert_eq!(got, c.used, "case {}", c.name);
        }
    }

    /// 준비 스텝 본문 검사 값에만 쓴 이름도 준비가 쓰는 이름이다(body-check A1 R1) — 정규식 값은 렌더하지
    /// 않으므로 아니다. UI와 함께 보는 공용 골든 행은 `testdata/setup_used_vars.json`의 `body_check_value`·
    /// `body_check_regex_excluded`(위 `used_names_match_shared_table`과
    /// `ui/src/scenario/__tests__/setupUsedVars.test.ts`가 읽는다).
    #[test]
    fn used_names_include_body_check_values() {
        let yaml = r#"
version: 1
name: t
setup:
  steps:
    - id: "01HX0000000000000000000001"
      name: s1
      type: http
      request: { method: GET, url: "http://h/x" }
      assert:
        - body: { path: $.code, op: eq, value: "{{a}}" }
        - body: { op: matches, value: "[{{b}}]" }
steps: []
"#;
        let sc = Scenario::from_yaml(yaml).unwrap();
        let candidates = vec!["a".to_string(), "b".to_string()];
        let got: Vec<String> = setup_used_names(&sc, &candidates).into_iter().collect();
        assert_eq!(got, vec!["a".to_string()]);
    }

    #[test]
    fn kept_names_cover_every_main_position() {
        let yaml = r#"version: 1
name: t
setup:
  steps:
    - { id: "01HX0000000000000000000001", name: login, type: http, request: { method: POST, url: "http://h/login", body: { form: { p: "{{password}}", c: "{{csrf}}" } } }, assert: [], extract: [{ var: csrf, from: body, path: "$.c" }, { var: password, from: body, path: "$.p" }] }
steps:
  - { id: "01HX0000000000000000000002", name: a, type: http, request: { method: GET, url: "http://h/{{n_url}}" }, assert: [] }
  - { id: "01HX0000000000000000000003", name: b, type: http, request: { method: GET, url: "http://h/b", headers: { X: "{{n_hdr}}" } }, assert: [] }
  - { id: "01HX0000000000000000000004", name: c, type: http, request: { method: POST, url: "http://h/c", body: { json: { k: ["{{n_json}}"] } } }, assert: [] }
  - { id: "01HX0000000000000000000005", name: d, type: http, request: { method: POST, url: "http://h/d", body: { raw: "x={{n_raw}}" } }, assert: [] }
  - id: "01HX0000000000000000000006"
    name: w
    type: loop
    while: { left: "{{n_while}}", op: eq, right: "1" }
    do:
      - { id: "01HX0000000000000000000007", name: e, type: http, request: { method: GET, url: "http://h/e" }, assert: [] }
  - id: "01HX0000000000000000000008"
    name: i
    type: if
    cond: { left: "{{n_if}}", op: eq, right: "1" }
    then:
      - { id: "01HX0000000000000000000009", name: f, type: http, request: { method: GET, url: "http://h/f" }, assert: [] }
    elif:
      - cond: { left: "z", op: eq, right: "z" }
        then:
          - { id: "01HX000000000000000000000A", name: g, type: http, request: { method: POST, url: "http://h/g", body: { form: { v: "{{n_elif}}" } } }, assert: [] }
  - id: "01HX000000000000000000000B"
    name: p
    type: parallel
    branches:
      - name: br
        steps:
          - { id: "01HX000000000000000000000C", name: h, type: http, request: { method: GET, url: "http://h/{{n_par}}" }, assert: [] }
"#;
        let sc = Scenario::from_yaml(yaml).unwrap();
        let eight = [
            "n_url", "n_hdr", "n_json", "n_raw", "n_while", "n_if", "n_par", "n_elif",
        ];
        let extra: Vec<String> = eight.iter().map(|s| s.to_string()).collect();
        let kept = names_kept_for_main(&sc, &extra).unwrap();
        let want: BTreeSet<String> = extra.iter().cloned().collect();
        assert_eq!(kept, want);
        assert!(!kept.contains("csrf") && !kept.contains("password"));
    }

    #[test]
    fn kept_names_fail_when_main_cannot_be_read() {
        let sc = Scenario::from_yaml(
            r#"version: 1
name: t
steps:
  - { id: "01HX0000000000000000000002", name: a, type: http, request: { method: GET, url: "http://h/{{n_url}}" }, assert: [] }
"#,
        )
        .unwrap();
        let extra = vec!["n_url".to_string()];
        let broken = serde_json::from_str::<serde_json::Value>("x");
        assert!(broken.is_err());
        assert!(names_kept_in(&sc, &extra, broken).is_err());
        let ok = names_kept_in(&sc, &extra, serde_json::to_value(&sc.steps)).unwrap();
        assert_eq!(
            ok.into_iter().collect::<Vec<_>>(),
            vec!["n_url".to_string()]
        );
    }

    fn cookie(url: &str, header: &str) -> SetCookie {
        SetCookie {
            url: url.into(),
            header: header.as_bytes().to_vec(),
        }
    }

    fn bundle(cookies: Vec<SetCookie>) -> SetupBundle {
        SetupBundle {
            values: Arc::default(),
            cookies,
        }
    }

    #[test]
    fn debug_shows_names_and_counts_only() {
        let mut m = BTreeMap::new();
        m.insert("token".to_string(), "SECRET_V".to_string());
        let b = SetupBundle {
            values: Arc::new(m),
            cookies: vec![cookie("http://h/SECRET_P", "sid=SECRET_C")],
        };
        let s = format!("{b:?}");
        for secret in ["SECRET_V", "SECRET_C", "SECRET_P"] {
            assert!(!s.contains(secret), "{s}");
        }
        assert!(s.contains("token"), "{s}");
        assert_eq!(s, r#"SetupBundle { values: ["token"], cookies: 1 }"#);
        assert_eq!(
            format!("{:?}", b.cookies[0]),
            "SetCookie { header_len: 12 }"
        );
    }

    #[test]
    fn byte_len_counts_names_values_and_cookies() {
        let mut m = BTreeMap::new();
        m.insert("ab".to_string(), "cde".to_string());
        let b = SetupBundle {
            values: Arc::new(m),
            cookies: vec![SetCookie {
                url: "http".into(),
                header: b"a=b; P".to_vec(),
            }],
        };
        assert_eq!(b.byte_len(), 15);
        assert_eq!(b.cookie_byte_len(), 10);
    }

    #[test]
    fn cookie_count_uses_jar_identity() {
        // 같은 Domain 쿠키를 받은 호스트가 달라도 하나.
        let sso = bundle(vec![
            cookie("http://auth.corp.com/l", "sid=1; Domain=corp.com; Path=/"),
            cookie("http://app.corp.com/l", "sid=1; Domain=corp.com; Path=/"),
        ]);
        assert_eq!(sso.cookie_count(), 1);
        // 호스트 전용 쿠키와 같은 호스트를 Domain으로 적은 쿠키는 하나.
        let host_only = bundle(vec![
            cookie("http://h.com/l", "sid=1; Path=/"),
            cookie("http://h.com/l", "sid=1; Domain=h.com; Path=/"),
        ]);
        assert_eq!(host_only.cookie_count(), 1);
    }

    #[test]
    fn cookie_count_domain_case_and_leading_dot_ignored() {
        let b = bundle(vec![
            cookie("http://h.com/x", "sid=1; Path=/; Domain=H.com"),
            cookie("http://h.com/x", "sid=1; Path=/; DOMAIN=.h.com"),
        ]);
        assert_eq!(b.cookie_count(), 1);
    }

    #[test]
    fn cookie_count_path_without_slash_falls_back_to_default() {
        let b = bundle(vec![
            cookie("http://h/login/a", "sid=1; Path=rel"),
            cookie("http://h/login/b", "sid=1"),
            cookie("http://h/login/c", "sid=1; Path=/login"),
        ]);
        assert_eq!(b.cookie_count(), 1);
    }

    #[test]
    fn cookie_count_bare_attributes_do_not_overwrite() {
        let b = bundle(vec![
            cookie("http://h/x", "sid=1; Path=/a; Path"),
            cookie("http://h/x", "sid=1; Path=/b; Path"),
        ]);
        assert_eq!(b.cookie_count(), 2);
        let d = bundle(vec![
            cookie("http://h.com/x", "sid=1; Path=/; Domain=h.com; Domain="),
            cookie("http://h.com/x", "sid=1; Path=/; Domain=h.com"),
        ]);
        assert_eq!(d.cookie_count(), 1);
    }

    #[test]
    fn cookie_count_ignores_repeats() {
        let same = cookie("http://h/login", "sid=1; Path=/");
        assert_eq!(bundle(vec![same.clone(); 60]).cookie_count(), 1);
        let differs = [
            cookie("http://h/login", "sid2=1; Path=/"),
            cookie("http://other/login", "sid=1; Path=/"),
            cookie("http://h/login", "sid=1; Path=/; Domain=h.com"),
            cookie("http://h/login", "sid=1; Path=/app"),
        ];
        for d in differs {
            assert_eq!(bundle(vec![same.clone(), d]).cookie_count(), 2);
        }
        assert_eq!(
            bundle(vec![
                same.clone(),
                cookie("http://h/login", "sid=1; path=/")
            ])
            .cookie_count(),
            1
        );
        assert_eq!(
            bundle(vec![
                cookie("http://h/login/a", "sid=1"),
                cookie("http://h/login/b", "sid=1"),
            ])
            .cookie_count(),
            1
        );
    }
}
