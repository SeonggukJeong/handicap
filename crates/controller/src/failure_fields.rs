//! 실패 응답 칸 — run이 만들어질 때 고정하는 스냅샷(상한 + 칸을 고른 본 스텝과 그 경로).
//! 리포트는 이 스냅샷으로 「어느 스텝의 어느 칸이었나」를 읽는다 — 시나리오 YAML은 run 뒤에 바뀔 수 있다.
//! (body-check B1 R4)

use handicap_engine::{FailureFields, FieldSource, Scenario, collect_failure_fields};
use handicap_proto::v1 as pb;
use prost::Message;
use serde::{Deserialize, Serialize};

use crate::store::metrics::FailureValueRow;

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

/// 창 칸 하나를 어떻게 저장할지 — `NullRejected`는 「기록 없음」으로 두되 사유(고정 낱말)를 경고에 싣는다.
#[derive(Debug, PartialEq, Eq)]
pub enum WindowFieldsVerdict {
    Store(Vec<u8>),
    Null,
    NullRejected(&'static str),
}

/// 부하기가 보낸 사전 항목을 스냅샷으로 거른다(부하기는 믿지 않는다). 스냅샷에 그 스텝이 있고,
/// 슬롯이 0이거나(1이면 그 스텝이 메시지 칸을 골랐고) `id < max_values`인 것만. 글자는 `max_chars`
/// 코드포인트로 다시 자르고 자르면 `truncated`. 반환 둘째 = 버린 수. 글자는 어디에도 쓰지 않는다.
pub fn sanitize_values(
    snap: &FailureFieldsSnapshot,
    run_id: &str,
    worker_id: &str,
    vals: &[pb::FailureFieldValue],
) -> (Vec<FailureValueRow>, usize) {
    let mut rows = Vec::with_capacity(vals.len());
    let mut dropped = 0usize;
    for v in vals {
        let slot_ok = match (snap.step(&v.step_id), v.slot) {
            (Some(_), 0) => true,
            (Some(st), 1) => st.message.is_some(),
            _ => false,
        };
        if !slot_ok || v.id >= snap.max_values {
            dropped += 1;
            continue;
        }
        let max = snap.max_chars as usize;
        let (text, cut) = match v.text.char_indices().nth(max) {
            Some((i, _)) => (v.text[..i].to_string(), true),
            None => (v.text.clone(), false),
        };
        rows.push(FailureValueRow {
            run_id: run_id.to_string(),
            worker_id: worker_id.to_string(),
            step_id: v.step_id.clone(),
            slot: i64::from(v.slot),
            id: i64::from(v.id),
            text,
            truncated: v.truncated || cut,
        });
    }
    (rows, dropped)
}

/// 창 칸 하나를 거른다. 칸 없는 스텝(`f == None`)은 경고 없는 `Null`, 그 밖의 어긋남은 `NullRejected`.
pub fn sanitize_window_fields(
    snap: &FailureFieldsSnapshot,
    step_id: &str,
    error_count: u64,
    f: Option<&pb::FailureFields>,
) -> WindowFieldsVerdict {
    use WindowFieldsVerdict::{Null, NullRejected, Store};
    let Some(f) = f else { return Null };
    let Some(st) = snap.step(step_id) else {
        return NullRejected("step_not_in_snapshot");
    };
    let k = snap.max_values as usize;
    if f.codes.len() > k {
        return NullRejected("too_many_codes");
    }
    let mut seen = vec![false; k];
    let mut sum: u64 = 0;
    for c in &f.codes {
        if c.code_id as usize >= k {
            return NullRejected("code_id_out_of_range");
        }
        if std::mem::replace(&mut seen[c.code_id as usize], true) {
            return NullRejected("duplicate_code_id");
        }
        if c.count == 0 {
            return NullRejected("zero_count");
        }
        match (st.message.is_some(), c.message) {
            (false, Some(_)) | (true, None) => return NullRejected("message_shape"),
            (true, Some(m)) if m < -2 || i64::from(m) >= i64::from(snap.max_values) => {
                return NullRejected("message_out_of_range");
            }
            _ => {}
        }
        let Some(n) = sum.checked_add(c.count) else {
            return NullRejected("overflow");
        };
        sum = n;
    }
    for n in [f.no_body, f.not_json, f.missing, f.not_scalar, f.other] {
        let Some(t) = sum.checked_add(n) else {
            return NullRejected("overflow");
        };
        sum = t;
    }
    if sum != error_count {
        return NullRejected("sum_mismatch");
    }
    Store(f.encode_to_vec())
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

    // ---- 거르기(R4): 부하기가 보낸 값은 믿지 않는다 ----

    fn snap(k: u32, l: u32) -> FailureFieldsSnapshot {
        FailureFieldsSnapshot {
            max_values: k,
            max_chars: l,
            steps: vec![
                SnapshotStep {
                    step_id: "A".into(),
                    code: "$.code".into(),
                    message: Some("$.message".into()),
                },
                SnapshotStep {
                    step_id: "B".into(),
                    code: "$.err".into(),
                    message: None,
                },
            ],
        }
    }

    fn val(step: &str, slot: u32, id: u32, text: &str, truncated: bool) -> pb::FailureFieldValue {
        pb::FailureFieldValue {
            step_id: step.into(),
            slot,
            id,
            text: text.into(),
            truncated,
        }
    }

    #[test]
    fn sanitize_values_drops_outside_snapshot() {
        let s = snap(3, 10);
        let vals = vec![
            val("ZZ", 0, 0, "x", false),  // 스냅샷 밖 스텝
            val("B", 1, 0, "x", false),   // 메시지 칸 없는 스텝의 슬롯 1
            val("A", 2, 0, "x", false),   // 모르는 슬롯
            val("A", 0, 3, "x", false),   // id == K
            val("A", 0, 2, "ok", false),  // id == K-1
            val("A", 1, 0, "msg", false), // 메시지 칸 있는 스텝의 슬롯 1
        ];
        let (rows, dropped) = sanitize_values(&s, "R", "w", &vals);
        assert_eq!(dropped, 4);
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (rows[0].step_id.as_str(), rows[0].slot, rows[0].id),
            ("A", 0, 2)
        );
        assert_eq!(rows[0].run_id, "R");
        assert_eq!(rows[0].worker_id, "w");
        assert_eq!(
            (rows[1].slot, rows[1].id, rows[1].text.as_str()),
            (1, 0, "msg")
        );
    }

    #[test]
    fn sanitize_values_recuts_text_to_max_chars() {
        let s = snap(3, 3);
        let vals = vec![
            val("A", 0, 0, "가나다라", false),
            val("A", 0, 1, "가나다라", true),
            val("A", 0, 2, "가나", false),
        ];
        let (rows, dropped) = sanitize_values(&s, "R", "w", &vals);
        assert_eq!(dropped, 0);
        assert_eq!(
            rows.iter()
                .map(|r| (r.text.as_str(), r.truncated))
                .collect::<Vec<_>>(),
            vec![("가나다", true), ("가나다", true), ("가나", false)]
        );
    }

    fn fcode(id: u32, count: u64, message: Option<i32>) -> pb::FailureCode {
        pb::FailureCode {
            code_id: id,
            count,
            message,
            varies: false,
        }
    }

    fn ff(codes: Vec<pb::FailureCode>, no_body: u64, other: u64) -> pb::FailureFields {
        pb::FailureFields {
            codes,
            no_body,
            other,
            ..Default::default()
        }
    }

    #[test]
    fn sanitize_window_fields_accepts_and_round_trips() {
        let s = snap(4, 10);
        // 메시지 번호 -1(없음)·-2(기록 못 함)는 경계 안.
        let f = ff(
            vec![
                fcode(0, 2, Some(1)),
                fcode(3, 1, Some(-1)),
                fcode(2, 1, Some(-2)),
            ],
            1,
            1,
        );
        match sanitize_window_fields(&s, "A", 6, Some(&f)) {
            WindowFieldsVerdict::Store(b) => {
                assert_eq!(pb::FailureFields::decode(b.as_slice()).unwrap(), f)
            }
            v => panic!("{v:?}"),
        }
        // 메시지 칸 없는 스텝은 message 없음.
        let f = ff(vec![fcode(1, 3, None)], 0, 0);
        assert!(matches!(
            sanitize_window_fields(&s, "B", 3, Some(&f)),
            WindowFieldsVerdict::Store(_)
        ));
        // 칸 없는 스텝·None.
        assert_eq!(
            sanitize_window_fields(&s, "ZZ", 3, None),
            WindowFieldsVerdict::Null
        );
        assert_eq!(
            sanitize_window_fields(&s, "A", 3, None),
            WindowFieldsVerdict::Null
        );
    }

    #[test]
    fn sanitize_window_fields_rejects() {
        use WindowFieldsVerdict::{Null, NullRejected};
        let s = snap(2, 10);
        let rej = |step: &str, ec: u64, f: pb::FailureFields| {
            sanitize_window_fields(&s, step, ec, Some(&f))
        };
        // 코드 합이 넘치는 경우(첫 합산 루프).
        assert_eq!(
            rej(
                "A",
                0,
                ff(
                    vec![fcode(0, u64::MAX, Some(0)), fcode(1, 1, Some(0))],
                    0,
                    0
                )
            ),
            NullRejected("overflow")
        );
        assert_eq!(
            rej(
                "A",
                3,
                ff(
                    vec![
                        fcode(0, 1, Some(0)),
                        fcode(1, 1, Some(0)),
                        fcode(1, 1, Some(0))
                    ],
                    0,
                    0
                )
            ),
            NullRejected("too_many_codes")
        );
        assert_eq!(
            rej("A", 1, ff(vec![fcode(2, 1, Some(0))], 0, 0)),
            NullRejected("code_id_out_of_range")
        );
        assert_eq!(
            rej(
                "A",
                2,
                ff(vec![fcode(1, 1, Some(0)), fcode(1, 1, Some(0))], 0, 0)
            ),
            NullRejected("duplicate_code_id")
        );
        assert_eq!(
            rej(
                "A",
                1,
                ff(vec![fcode(0, 0, Some(0)), fcode(1, 1, Some(0))], 0, 0)
            ),
            NullRejected("zero_count")
        );
        // 메시지 칸 없는 스텝에 message 있음 / 있는 스텝에 없음.
        assert_eq!(
            rej("B", 1, ff(vec![fcode(0, 1, Some(0))], 0, 0)),
            NullRejected("message_shape")
        );
        assert_eq!(
            rej("A", 1, ff(vec![fcode(0, 1, None)], 0, 0)),
            NullRejected("message_shape")
        );
        assert_eq!(
            rej("A", 1, ff(vec![fcode(0, 1, Some(2))], 0, 0)),
            NullRejected("message_out_of_range")
        );
        assert_eq!(
            rej("A", 1, ff(vec![fcode(0, 1, Some(-3))], 0, 0)),
            NullRejected("message_out_of_range")
        );
        assert_eq!(
            rej("A", 0, ff(vec![fcode(0, u64::MAX, Some(0))], 1, 0)),
            NullRejected("overflow")
        );
        assert_eq!(
            rej("A", 5, ff(vec![fcode(0, 1, Some(0))], 0, 0)),
            NullRejected("sum_mismatch")
        );
        // 스냅샷에 없는 스텝에 칸을 실었다.
        assert_eq!(
            rej("ZZ", 1, ff(vec![fcode(0, 1, None)], 0, 0)),
            NullRejected("step_not_in_snapshot")
        );
        assert_eq!(
            rej("ZZ", 0, pb::FailureFields::default()),
            NullRejected("step_not_in_snapshot")
        );
        assert_eq!(sanitize_window_fields(&s, "ZZ", 1, None), Null);
    }
}
