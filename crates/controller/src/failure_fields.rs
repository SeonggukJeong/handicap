//! 실패 응답 칸 — run이 만들어질 때 고정하는 스냅샷(상한 + 칸을 고른 본 스텝과 그 경로).
//! 리포트는 이 스냅샷으로 「어느 스텝의 어느 칸이었나」를 읽는다 — 시나리오 YAML은 run 뒤에 바뀔 수 있다.
//! (body-check B1 R4)

use handicap_engine::{FailureFields, FieldSource, Scenario, collect_failure_fields};
use serde::{Deserialize, Serialize};

/// 스냅샷 한 줄 — 칸을 고른 스텝. 경로는 시나리오에 적힌 글자 그대로(서버가 본 값이 아니다).
/// `message`는 고르지 않았으면 `null`로 직렬화한다(키가 있다).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SnapshotStep {
    pub step_id: String,
    pub code: String,
    pub message: Option<String>,
}

/// `runs.failure_fields_snapshot` JSON의 모양.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct FailureFieldsSnapshot {
    pub max_values: u32,
    pub max_chars: u32,
    pub steps: Vec<SnapshotStep>,
}

fn path_text(src: &FieldSource) -> String {
    let FieldSource::JsonPath(p) = src;
    p.clone()
}

fn snapshot_step(step_id: &str, ff: &FailureFields) -> SnapshotStep {
    let spec = ff.spec();
    SnapshotStep {
        step_id: step_id.to_string(),
        code: path_text(&spec.code),
        message: spec.message.as_ref().map(path_text),
    }
}

/// 본 스텝(준비 스텝 아님)에서 칸을 고른 스텝을 시나리오 순서대로. 없으면 `None`.
pub fn snapshot_of(
    sc: &Scenario,
    max_values: u32,
    max_chars: u32,
) -> Option<FailureFieldsSnapshot> {
    let steps: Vec<SnapshotStep> = collect_failure_fields(&sc.steps)
        .into_iter()
        .map(|(id, ff)| snapshot_step(id, ff))
        .collect();
    if steps.is_empty() {
        return None;
    }
    Some(FailureFieldsSnapshot {
        max_values,
        max_chars,
        steps,
    })
}

impl FailureFieldsSnapshot {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("스냅샷은 글자와 숫자뿐이라 직렬화가 실패하지 않는다")
    }

    /// 읽지 못하면 `None` — 호출자가 「옛 run」처럼 다룬다(값 글자는 어떤 로그에도 쓰지 않는다).
    pub fn from_json(s: &str) -> Option<Self> {
        serde_json::from_str(s).ok()
    }

    pub fn step(&self, id: &str) -> Option<&SnapshotStep> {
        self.steps.iter().find(|s| s.step_id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scenario(setup: &str, steps: &str) -> Scenario {
        Scenario::from_yaml(&format!("version: 1\nname: t\n{setup}steps:\n{steps}")).unwrap()
    }

    const A: &str = "  - id: \"01JABCDEFGHJKMNPQRSTVWXYZ1\"\n    name: a\n    type: http\n    request:\n      method: GET\n      url: \"http://x/\"\n    failure_fields: { code: $.code, message: $.message }\n";
    const B_IN_LOOP: &str = "  - id: \"01JABCDEFGHJKMNPQRSTVWXYZ2\"\n    name: lp\n    type: loop\n    repeat: 1\n    do:\n      - id: \"01JABCDEFGHJKMNPQRSTVWXYZ3\"\n        name: b\n        type: http\n        request:\n          method: GET\n          url: \"http://x/\"\n        failure_fields: { code: $.err }\n";
    const PLAIN: &str = "  - id: \"01JABCDEFGHJKMNPQRSTVWXYZ4\"\n    name: p\n    type: http\n    request:\n      method: GET\n      url: \"http://x/\"\n";

    #[test]
    fn snapshot_lists_main_steps_in_order() {
        let sc = scenario("", &format!("{A}{PLAIN}{B_IN_LOOP}"));
        let snap = snapshot_of(&sc, 7, 9).unwrap();
        assert_eq!(snap.max_values, 7);
        assert_eq!(snap.max_chars, 9);
        assert_eq!(
            snap.steps,
            vec![
                SnapshotStep {
                    step_id: "01JABCDEFGHJKMNPQRSTVWXYZ1".into(),
                    code: "$.code".into(),
                    message: Some("$.message".into()),
                },
                SnapshotStep {
                    step_id: "01JABCDEFGHJKMNPQRSTVWXYZ3".into(),
                    code: "$.err".into(),
                    message: None,
                },
            ]
        );
        assert_eq!(
            snap.step("01JABCDEFGHJKMNPQRSTVWXYZ3")
                .map(|s| s.code.as_str()),
            Some("$.err")
        );
        assert!(snap.step("01JABCDEFGHJKMNPQRSTVWXYZ4").is_none());
    }

    #[test]
    fn snapshot_none_without_fields() {
        let sc = scenario("", PLAIN);
        assert!(snapshot_of(&sc, 100, 200).is_none());
    }

    #[test]
    fn snapshot_json_round_trip() {
        let sc = scenario("", &format!("{A}{B_IN_LOOP}"));
        let snap = snapshot_of(&sc, 100, 200).unwrap();
        let json = snap.to_json();
        assert_eq!(
            json,
            r#"{"max_values":100,"max_chars":200,"steps":[{"step_id":"01JABCDEFGHJKMNPQRSTVWXYZ1","code":"$.code","message":"$.message"},{"step_id":"01JABCDEFGHJKMNPQRSTVWXYZ3","code":"$.err","message":null}]}"#
        );
        assert_eq!(FailureFieldsSnapshot::from_json(&json), Some(snap));
        assert_eq!(FailureFieldsSnapshot::from_json("not json"), None);
    }
}
