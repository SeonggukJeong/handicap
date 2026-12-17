//! 준비 스텝 공유(`Profile.setup_share`): 값 해석과 시나리오 대조 검사 (spec D1).
//! 준비를 실제로 돌리는 쪽은 이 모듈의 결과(`SetupBindings`·`setup_run_count`)만 읽는다.

use handicap_engine::Scenario;

use crate::binding::{DataBinding, Mapping};
use crate::store::runs::Profile;

const UNKNOWN_VALUE: &str = "setup_share must be \"once\" or \"per_row\"";
const NOT_CONNECTED: &str = "준비 스텝에서 쓰는 값이 데이터셋 열에 연결돼 있지 않아 '데이터 한 행에 한 번씩'을 쓸 수 없습니다";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupShare {
    Once,
    PerRow,
}

impl SetupShare {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "once" => Some(Self::Once),
            "per_row" => Some(Self::PerRow),
            _ => None,
        }
    }

    /// 프로필의 방식. 없음·알 수 없는 값은 `None`(= 슬롯·VU마다 한 번씩).
    pub fn of(p: &Profile) -> Option<Self> {
        p.setup_share.as_deref().and_then(Self::parse)
    }
}

/// 검사 강도. 꺼진 스케줄은 아직 실행되지 않으므로 시나리오·데이터셋이 바뀐 뒤에도 저장은 된다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupGate {
    Enforce,
    DisabledSchedule,
}

/// `Profile::data_bindings()` 순서의 준비 바인딩 표시. 목록 밖 자리는 준비 바인딩이 아니다.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SetupBindings {
    prep: Vec<bool>,
    skip_row_checks: bool,
}

impl SetupBindings {
    pub fn none() -> Self {
        Self::default()
    }

    pub fn is_prep(&self, i: usize) -> bool {
        self.prep.get(i).copied().unwrap_or(false)
    }

    /// 행 수 기반 검사(`unique` 행 < 부하기 수, `per_iteration` 상한)를 이 바인딩에 적용하는가.
    /// 준비 바인딩은 부하기로 스트리밍되지 않으므로 면제다.
    pub fn checks_rows(&self, i: usize) -> bool {
        !self.skip_row_checks && !self.is_prep(i)
    }
}

/// 열 매핑 변수가 하나라도 준비 스텝이 쓰는 이름이면 준비 바인딩.
/// 앞선 준비 스텝이 추출하는 이름과 고정값 매핑만 쓰이는 바인딩은 아니다.
pub fn prep_bindings(scenario: &Scenario, bindings: &[&DataBinding]) -> Vec<bool> {
    let candidates: Vec<String> = bindings
        .iter()
        .flat_map(|b| b.mappings.iter())
        .filter_map(|m| match m {
            Mapping::Column { var, .. } => Some(var.clone()),
            Mapping::Literal { .. } => None,
        })
        .collect();
    if candidates.is_empty() {
        return vec![false; bindings.len()];
    }
    let used = handicap_engine::setup_used_names(scenario, &candidates);
    bindings
        .iter()
        .map(|b| {
            b.mappings
                .iter()
                .any(|m| matches!(m, Mapping::Column { var, .. } if used.contains(var)))
        })
        .collect()
}

/// 준비 스텝을 돌릴 횟수 K. `Once` = 1, `PerRow` = `min(준비 바인딩 행 수의 최댓값, units)`.
/// 늘 1 이상이다 — 검사를 거치지 않은 0행 바인딩은 한 번 실행되어 「행을 읽지 못함」으로 실패한다.
pub fn setup_run_count(share: SetupShare, prep_row_counts: &[u64], units: u32) -> u32 {
    match share {
        SetupShare::Once => 1,
        SetupShare::PerRow => {
            let rows = prep_row_counts.iter().copied().max().unwrap_or(0);
            rows.min(u64::from(units)).max(1) as u32
        }
    }
}

/// `setup_share`를 시나리오와 맞춰 본다. 키가 없으면 시나리오를 읽지 않는다.
/// 준비 스텝이 없으면 키를 지운다(저장되는 프로필에 남지 않게 호출자는 이 뒤의 프로필을 저장한다).
pub fn resolve_setup_share(
    profile: &mut Profile,
    scenario_yaml: &str,
    gate: SetupGate,
) -> Result<SetupBindings, String> {
    let Some(raw) = profile.setup_share.as_deref() else {
        return Ok(SetupBindings::none());
    };
    let share = SetupShare::parse(raw).ok_or_else(|| UNKNOWN_VALUE.to_string())?;
    let skip_row_checks = gate == SetupGate::DisabledSchedule;
    let scenario =
        Scenario::from_yaml(scenario_yaml).map_err(|e| format!("시나리오 파싱 실패: {e}"))?;
    if scenario.setup_steps().is_empty() {
        profile.setup_share = None;
        return Ok(SetupBindings {
            prep: Vec::new(),
            skip_row_checks,
        });
    }
    let prep = prep_bindings(&scenario, &profile.data_bindings());
    if share == SetupShare::PerRow && !prep.iter().any(|p| *p) && gate == SetupGate::Enforce {
        return Err(NOT_CONNECTED.to_string());
    }
    Ok(SetupBindings {
        prep,
        skip_row_checks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::runs::Profile;
    use handicap_engine::Scenario;
    use serde_json::json;

    const NO_CONNECT: &str = "준비 스텝에서 쓰는 값이 데이터셋 열에 연결돼 있지 않아 '데이터 한 행에 한 번씩'을 쓸 수 없습니다";

    /// 준비 스텝 하나가 `{{user}}`를 쓰는 시나리오.
    const YAML: &str = r#"version: 1
name: t
setup:
  steps:
    - { id: "01HX0000000000000000000001", name: login, type: http, request: { method: POST, url: "http://h/login/{{user}}" }, assert: [] }
steps:
  - { id: "01HX0000000000000000000002", name: main, type: http, request: { method: GET, url: "http://h/" }, assert: [] }
"#;

    /// 둘째 준비 스텝이 `csrf`를 쓰는데 첫 스텝이 그것을 추출한다.
    const YAML_EXTRACT: &str = r#"version: 1
name: t
setup:
  steps:
    - { id: "01HX0000000000000000000001", name: a, type: http, request: { method: GET, url: "http://h/a" }, assert: [], extract: [{ var: csrf, from: body, path: "$.c" }] }
    - { id: "01HX0000000000000000000003", name: b, type: http, request: { method: POST, url: "http://h/b/{{csrf}}" }, assert: [] }
steps:
  - { id: "01HX0000000000000000000002", name: main, type: http, request: { method: GET, url: "http://h/" }, assert: [] }
"#;

    const YAML_NO_SETUP: &str = r#"version: 1
name: t
steps:
  - { id: "01HX0000000000000000000002", name: main, type: http, request: { method: GET, url: "http://h/" }, assert: [] }
"#;

    fn profile(share: Option<&str>, bindings: serde_json::Value) -> Profile {
        let mut v = json!({ "vus": 1, "duration_seconds": 1, "data_bindings": bindings });
        if let Some(s) = share {
            v["setup_share"] = json!(s);
        }
        serde_json::from_value(v).unwrap()
    }

    fn col(var: &str) -> serde_json::Value {
        json!({ "dataset_id": "d", "policy": "unique", "mappings": [{ "kind": "column", "var": var, "column": "c" }] })
    }

    fn lit(var: &str) -> serde_json::Value {
        json!({ "dataset_id": "d", "policy": "unique", "mappings": [{ "kind": "literal", "var": var, "value": "v" }] })
    }

    #[test]
    fn absent_key_does_not_parse_scenario() {
        let mut p = profile(None, json!([]));
        let b = resolve_setup_share(&mut p, "not: [valid", SetupGate::Enforce).unwrap();
        assert!(!b.is_prep(0));
        assert!(b.checks_rows(0));
        assert_eq!(p.setup_share, None);
    }

    #[test]
    fn unknown_value_is_rejected_even_without_setup_steps() {
        for gate in [SetupGate::Enforce, SetupGate::DisabledSchedule] {
            let mut p = profile(Some("twice"), json!([]));
            let e = resolve_setup_share(&mut p, YAML_NO_SETUP, gate).unwrap_err();
            assert_eq!(e, "setup_share must be \"once\" or \"per_row\"");
        }
    }

    #[test]
    fn unparsable_scenario_with_key_is_an_error() {
        let mut p = profile(Some("once"), json!([]));
        let e = resolve_setup_share(&mut p, "not: [valid", SetupGate::Enforce).unwrap_err();
        assert!(e.starts_with("시나리오 파싱 실패: "), "{e}");
    }

    #[test]
    fn no_setup_steps_drops_key() {
        for share in ["once", "per_row"] {
            let mut p = profile(Some(share), json!([col("user")]));
            let b = resolve_setup_share(&mut p, YAML_NO_SETUP, SetupGate::Enforce).unwrap();
            assert_eq!(p.setup_share, None, "{share}");
            assert!(!b.is_prep(0));
            assert!(b.checks_rows(0));
        }
    }

    #[test]
    fn per_row_needs_a_connected_column() {
        // 준비가 쓰는 user가 고정값 매핑뿐이면 연결 없음.
        let mut p = profile(Some("per_row"), json!([lit("user")]));
        let e = resolve_setup_share(&mut p, YAML, SetupGate::Enforce).unwrap_err();
        assert_eq!(e, NO_CONNECT);
        // 바인딩이 아예 없어도 같다.
        let mut p = profile(Some("per_row"), json!([]));
        let e = resolve_setup_share(&mut p, YAML, SetupGate::Enforce).unwrap_err();
        assert_eq!(e, NO_CONNECT);
        // 열 매핑이면 통과하고 그 바인딩만 준비 바인딩.
        let mut p = profile(Some("per_row"), json!([col("other"), col("user")]));
        let b = resolve_setup_share(&mut p, YAML, SetupGate::Enforce).unwrap();
        assert_eq!(p.setup_share.as_deref(), Some("per_row"));
        assert!(!b.is_prep(0));
        assert!(b.is_prep(1));
        assert!(b.checks_rows(0));
        assert!(!b.checks_rows(1));
        assert!(!b.is_prep(7));
    }

    #[test]
    fn once_without_connection_is_allowed() {
        let mut p = profile(Some("once"), json!([lit("user")]));
        let b = resolve_setup_share(&mut p, YAML, SetupGate::Enforce).unwrap();
        assert_eq!(p.setup_share.as_deref(), Some("once"));
        assert!(!b.is_prep(0));
    }

    #[test]
    fn disabled_schedule_skips_connection_error_and_row_checks() {
        let mut p = profile(Some("per_row"), json!([lit("user")]));
        let b = resolve_setup_share(&mut p, YAML, SetupGate::DisabledSchedule).unwrap();
        assert!(!b.checks_rows(0));
        // 키를 지우게 되는 경우도 행 검사를 건너뛴다.
        let mut p = profile(Some("once"), json!([col("user")]));
        let b = resolve_setup_share(&mut p, YAML_NO_SETUP, SetupGate::DisabledSchedule).unwrap();
        assert_eq!(p.setup_share, None);
        assert!(!b.checks_rows(0));
        // 키가 없던 프로필은 꺼진 스케줄이어도 그대로 검사한다.
        let mut p = profile(None, json!([col("user")]));
        let b = resolve_setup_share(&mut p, YAML, SetupGate::DisabledSchedule).unwrap();
        assert!(b.checks_rows(0));
    }

    #[test]
    fn earlier_extract_is_not_a_prep_variable() {
        let sc = Scenario::from_yaml(YAML_EXTRACT).unwrap();
        let mut p = profile(Some("per_row"), json!([col("csrf")]));
        assert!(
            resolve_setup_share(&mut p, YAML_EXTRACT, SetupGate::Enforce).is_err(),
            "csrf만 매핑한 바인딩은 준비 바인딩이 아니다"
        );
        let p = profile(None, json!([col("csrf")]));
        assert_eq!(prep_bindings(&sc, &p.data_bindings()), vec![false]);
    }

    #[test]
    fn setup_run_count_cases() {
        assert_eq!(setup_run_count(SetupShare::PerRow, &[5], 200), 5);
        assert_eq!(
            setup_run_count(SetupShare::PerRow, &[250_000], 10_000),
            10_000
        );
        assert_eq!(setup_run_count(SetupShare::PerRow, &[3, 7], 50), 7);
        assert_eq!(setup_run_count(SetupShare::Once, &[5], 200), 1);
        assert_eq!(setup_run_count(SetupShare::Once, &[], 200), 1);
    }

    #[test]
    fn setup_run_count_is_at_least_one() {
        assert_eq!(setup_run_count(SetupShare::PerRow, &[0], 200), 1);
        assert_eq!(setup_run_count(SetupShare::PerRow, &[], 200), 1);
        assert_eq!(setup_run_count(SetupShare::PerRow, &[5], 0), 1);
    }

    #[test]
    fn parse_and_of() {
        assert_eq!(SetupShare::parse("once"), Some(SetupShare::Once));
        assert_eq!(SetupShare::parse("per_row"), Some(SetupShare::PerRow));
        assert_eq!(SetupShare::parse("x"), None);
        let p = profile(Some("per_row"), json!([]));
        assert_eq!(SetupShare::of(&p), Some(SetupShare::PerRow));
        assert_eq!(SetupShare::of(&profile(None, json!([]))), None);
    }

    #[test]
    fn profile_without_share_serializes_without_key() {
        let p = profile(None, json!([]));
        let v = serde_json::to_value(&p).unwrap();
        assert!(!v.as_object().unwrap().contains_key("setup_share"));
        let p = profile(Some("once"), json!([]));
        let v = serde_json::to_value(&p).unwrap();
        assert_eq!(v["setup_share"], "once");
    }
}
