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
        // 메시지 칸이 없는 스텝은 메시지 참조도 「다른 메시지」 표시도 갖지 않는다.
        if st.message.is_none() && c.varies {
            return NullRejected("message_shape");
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

// ---- 리포트(R5): 창 칸을 한 번 흘려 읽고, 스텝 하나씩 사전을 읽어 글자로 합친다 ----

/// 메시지 참조 숫자(와이어·DB 공통): `≥0` 사전 번호 · `-1` 메시지 없음 · `-2` 기록 못 함.
const MSG_NONE: i32 = -1;
const MSG_UNRECORDED: i32 = -2;

/// (스텝, 부하기, 코드 번호)마다 훑는 동안 드는 숫자 — 글자는 들지 않는다(R11).
struct CodeAcc {
    count: u64,
    /// 이 (부하기, 번호)가 처음 나온 창의 초 — 흐름이 초 순이라 처음 본 것이 가장 이르다.
    first_ts: i64,
    /// 그 창의 처음 메시지 참조(메시지 칸을 고르지 않았으면 None).
    first_msg: Option<i32>,
    /// 처음 본 「기록된 메시지」(번호 또는 -1).
    recorded: Option<i32>,
    /// 같은 부하기 안에서 다른 기록된 메시지가 나왔다(다른 번호 = 다른 글자).
    recorded_multi: bool,
    /// 「기록 못 함」이 나왔다.
    unrecorded: bool,
    /// 어느 창에 「다른 메시지」 표시가 있었다.
    varies: bool,
}

#[derive(Default)]
struct StepAcc {
    seen: bool,
    unrecorded: bool,
    no_body: u64,
    not_json: u64,
    missing: u64,
    not_scalar: u64,
    other: u64,
    /// (부하기 색인, 코드 번호)
    codes: std::collections::HashMap<(u32, u32), CodeAcc>,
    /// 흐름에서 본 모든 메시지 번호(≥0) — (부하기 색인, 번호). 하나라도 사전에 없으면 기록 없음(R5).
    /// 크기 상한 = 부하기 수 × 메시지 사전 상한(번호만, 글자 없음).
    msg_ids: std::collections::HashSet<(u32, i32)>,
}

impl StepAcc {
    fn mark_unrecorded(&mut self) {
        self.unrecorded = true;
        self.codes = std::collections::HashMap::new();
        self.msg_ids = std::collections::HashSet::new();
    }

    /// 창 칸 하나를 더한다. 어긋난 칸(풀 수 없음·메시지 모양·범위 밖·Σ ≠ error_count)이면 false.
    fn add_cell(&mut self, worker: u32, ts: i64, has_msg: bool, ec: u64, bytes: &[u8]) -> bool {
        let Ok(f) = pb::FailureFields::decode(bytes) else {
            return false;
        };
        let mut sum: u64 = 0;
        for c in &f.codes {
            match (has_msg, c.message) {
                (false, None) => {}
                (true, Some(m)) if m >= MSG_UNRECORDED => {}
                _ => return false,
            }
            let Some(n) = sum.checked_add(c.count) else {
                return false;
            };
            sum = n;
        }
        for n in [f.no_body, f.not_json, f.missing, f.not_scalar, f.other] {
            let Some(t) = sum.checked_add(n) else {
                return false;
            };
            sum = t;
        }
        if sum != ec {
            return false;
        }
        for c in &f.codes {
            let e = self
                .codes
                .entry((worker, c.code_id))
                .or_insert_with(|| CodeAcc {
                    count: 0,
                    first_ts: ts,
                    first_msg: c.message,
                    recorded: None,
                    recorded_multi: false,
                    unrecorded: false,
                    varies: false,
                });
            e.count = e.count.saturating_add(c.count);
            e.varies |= c.varies;
            if let Some(m) = c.message {
                if m >= 0 {
                    self.msg_ids.insert((worker, m));
                }
                if m == MSG_UNRECORDED {
                    e.unrecorded = true;
                } else {
                    match e.recorded {
                        None => e.recorded = Some(m),
                        Some(r) if r != m => e.recorded_multi = true,
                        Some(_) => {}
                    }
                }
            }
        }
        self.no_body = self.no_body.saturating_add(f.no_body);
        self.not_json = self.not_json.saturating_add(f.not_json);
        self.missing = self.missing.saturating_add(f.missing);
        self.not_scalar = self.not_scalar.saturating_add(f.not_scalar);
        self.other = self.other.saturating_add(f.other);
        true
    }
}

/// 사전에서 푼 메시지 — 글자는 그 스텝의 사전을 빌린다.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Msg<'a> {
    Text(&'a str, bool),
    NoMessage,
    Unrecorded,
}

impl Msg<'_> {
    fn first(self) -> crate::report::FirstMessage {
        use crate::report::FirstMessage;
        match self {
            Msg::Text(t, truncated) => FirstMessage::Text {
                text: t.to_string(),
                truncated,
            },
            Msg::NoMessage => FirstMessage::NoMessage,
            Msg::Unrecorded => FirstMessage::Unrecorded,
        }
    }
}

/// 글자로 합친 코드 한 줄의 메시지 상태 재료.
struct MsgMerge<'a> {
    varies: bool,
    recorded: Option<Msg<'a>>,
    unrecorded: bool,
    /// (초, 부하기 id, 처음 메시지) — 가장 이른 것.
    first: (i64, &'a str, Msg<'a>),
}

/// 사전 열쇠: (부하기 색인, 슬롯, 번호) → (글자, 잘림).
type Dict = std::collections::HashMap<(u32, i64, i64), (String, bool)>;

fn resolve<'a>(dict: &'a Dict, w: u32, m: i32) -> Option<Msg<'a>> {
    match m {
        MSG_NONE => Some(Msg::NoMessage),
        MSG_UNRECORDED => Some(Msg::Unrecorded),
        m if m >= 0 => dict
            .get(&(w, 1, i64::from(m)))
            .map(|(t, tr)| Msg::Text(t.as_str(), *tr)),
        _ => None,
    }
}

/// 스텝 하나를 글자로 합쳐 건수를 낸다. 쓰인 번호가 사전에 없으면 None(기록 없음).
fn merge_step(
    acc: &StepAcc,
    dict: &Dict,
    workers: &[String],
    has_msg: bool,
    max_values: u32,
) -> Option<crate::report::FailureFieldCounts> {
    use crate::report::{FailureCodeRow, FailureFieldCounts, MessageState};
    use std::collections::BTreeMap;
    // 흐름에서 본 메시지 번호가 하나라도 사전에 없으면 기록 없음 — 처음·기록 번호만 보면
    // 뒤 창의 다른 번호가 빠진 것을 「여러 가지」로 잘못 보인다.
    if acc
        .msg_ids
        .iter()
        .any(|&(w, m)| !dict.contains_key(&(w, 1, i64::from(m))))
    {
        return None;
    }
    // 열쇠 순서 = 글자 오름차순, 같으면 잘림 거짓 먼저 — 건수 정렬의 동점 순서가 된다.
    let mut merged: BTreeMap<(&str, bool), (u64, Option<MsgMerge<'_>>)> = BTreeMap::new();
    for (&(w, code_id), c) in &acc.codes {
        let (text, truncated) = dict.get(&(w, 0, i64::from(code_id)))?;
        let wid = workers[w as usize].as_str();
        let slot = merged
            .entry((text.as_str(), *truncated))
            .or_insert((0, None));
        slot.0 = slot.0.saturating_add(c.count);
        if !has_msg {
            continue;
        }
        let first = resolve(dict, w, c.first_msg?)?;
        let recorded = match c.recorded {
            Some(r) => Some(resolve(dict, w, r)?),
            None => None,
        };
        // 규칙 2·3(같은 부하기 안)·4: 이 부하기만으로 「여러 가지」인가.
        let own_varies = c.varies || c.recorded_multi || (c.recorded.is_some() && c.unrecorded);
        match &mut slot.1 {
            None => {
                slot.1 = Some(MsgMerge {
                    varies: own_varies,
                    recorded,
                    unrecorded: c.unrecorded,
                    first: (c.first_ts, wid, first),
                });
            }
            Some(mm) => {
                mm.varies |= own_varies;
                // 규칙 3(부하기 사이): 기록된 메시지는 글자로 비교한다.
                if let Some(r) = recorded {
                    match mm.recorded {
                        None => mm.recorded = Some(r),
                        Some(p) if p != r => mm.varies = true,
                        Some(_) => {}
                    }
                }
                mm.unrecorded |= c.unrecorded;
                if (c.first_ts, wid) < (mm.first.0, mm.first.1) {
                    mm.first = (c.first_ts, wid, first);
                }
            }
        }
    }
    let mut codes: Vec<FailureCodeRow> = merged
        .into_iter()
        .map(|((text, truncated), (count, mm))| FailureCodeRow {
            value: text.to_string(),
            truncated,
            count,
            message: mm.map(|mm| {
                if mm.varies {
                    MessageState::Varies {
                        first: mm.first.2.first(),
                    }
                } else if mm.unrecorded {
                    MessageState::Unknown
                } else {
                    match mm.recorded {
                        Some(Msg::Text(t, truncated)) => MessageState::Same {
                            text: t.to_string(),
                            truncated,
                        },
                        Some(Msg::NoMessage) => MessageState::NoMessage,
                        // 창마다 처음 메시지가 있으므로 「기록 못 함」이 없으면 기록된 것이 있다.
                        Some(Msg::Unrecorded) | None => MessageState::Unknown,
                    }
                }
            }),
        })
        .collect();
    // 안정 정렬 — 같은 건수는 위 글자 순서를 지킨다.
    codes.sort_by_key(|c| std::cmp::Reverse(c.count));
    let mut other = acc.other;
    let k = max_values as usize;
    if codes.len() > k {
        let rest = codes[k..]
            .iter()
            .fold(0u64, |s, c| s.saturating_add(c.count));
        other = other.saturating_add(rest);
        codes.truncate(k);
    }
    Some(FailureFieldCounts {
        codes,
        no_body: acc.no_body,
        not_json: acc.not_json,
        missing: acc.missing,
        not_scalar: acc.not_scalar,
        other,
    })
}

/// 스냅샷 스텝 중 범위 안 행이 하나라도 있는 스텝의 집계(스냅샷 순서). `range` = `[lo, hi)` 초 —
/// `build_report`의 `counted`와 같은 식. 창 칸은 한 번만 흘려 읽고(숫자만 든다), 흐름이 끝난 뒤
/// 스텝 하나씩 사전을 읽어 맞추고 버린다.
pub(crate) async fn step_reports(
    db: &crate::store::Db,
    run_id: &str,
    snap: &FailureFieldsSnapshot,
    range: Option<(i64, i64)>,
) -> sqlx::Result<Vec<(String, crate::report::FailureFieldsReport)>> {
    use futures::StreamExt;
    use std::collections::HashMap;
    let index: HashMap<&str, usize> = snap
        .steps
        .iter()
        .enumerate()
        .map(|(i, s)| (s.step_id.as_str(), i))
        .collect();
    let mut accs: Vec<StepAcc> = snap.steps.iter().map(|_| StepAcc::default()).collect();
    let mut workers: Vec<String> = Vec::new();
    let mut worker_ix: HashMap<String, u32> = HashMap::new();
    {
        let mut cells = std::pin::pin!(crate::store::metrics::failure_field_cells(
            db, run_id, range
        ));
        while let Some(row) = cells.next().await {
            let row = row?;
            let Some(&si) = index.get(row.step_id.as_str()) else {
                continue;
            };
            let acc = &mut accs[si];
            acc.seen = true;
            if acc.unrecorded {
                continue;
            }
            let ec = u64::try_from(row.error_count).unwrap_or(0);
            let Some(bytes) = row.failure_fields.as_deref() else {
                // NULL + 실패 없음 = 빈 기록, NULL + 실패 있음 = 기록 없음(R4 NULL 풀이).
                if ec > 0 {
                    acc.mark_unrecorded();
                }
                continue;
            };
            let w = match worker_ix.get(row.worker_id.as_str()) {
                Some(&w) => w,
                None => {
                    let w = workers.len() as u32;
                    workers.push(row.worker_id.clone());
                    worker_ix.insert(row.worker_id, w);
                    w
                }
            };
            let has_msg = snap.steps[si].message.is_some();
            if !acc.add_cell(w, row.ts_second, has_msg, ec, bytes) {
                acc.mark_unrecorded();
            }
        }
    }
    let mut out = Vec::new();
    for (st, acc) in snap.steps.iter().zip(accs) {
        if !acc.seen {
            continue;
        }
        let has_msg = st.message.is_some();
        let counts = if acc.unrecorded {
            None
        } else if acc.codes.is_empty() {
            merge_step(&acc, &Dict::new(), &workers, has_msg, snap.max_values)
        } else {
            let mut dict = Dict::new();
            for v in crate::store::metrics::failure_values_for_step(db, run_id, &st.step_id).await?
            {
                // 창에 나오지 않은 부하기의 항목은 쓰이지 않는다.
                if let Some(&w) = worker_ix.get(v.worker_id.as_str()) {
                    dict.insert((w, v.slot, v.id), (v.text, v.truncated));
                }
            }
            merge_step(&acc, &dict, &workers, has_msg, snap.max_values)
        };
        out.push((
            st.step_id.clone(),
            crate::report::FailureFieldsReport {
                code_path: st.code.clone(),
                message_path: st.message.clone(),
                max_values: snap.max_values,
                max_chars: snap.max_chars,
                counts,
            },
        ));
    }
    Ok(out)
}

/// 리포트 스텝에 `failure_fields`를 붙인다(R5). 스냅샷이 NULL이거나 읽을 수 없으면 아무것도
/// 읽지 않고 돌아간다(옛 run 리포트 바이트 그대로). `range`는 그 리포트의 범위(유지 구간 `[lo, hi)`,
/// 전체면 None) — `build_report`에 준 범위와 같아야 불변식이 맞는다.
pub async fn attach_failure_fields(
    db: &crate::store::Db,
    run: &crate::store::runs::RunRow,
    range: Option<(i64, i64)>,
    report: &mut crate::report::ReportJson,
) -> sqlx::Result<()> {
    let Some(raw) = run.failure_fields_snapshot.as_deref() else {
        return Ok(());
    };
    let Some(snap) = FailureFieldsSnapshot::from_json(raw) else {
        // 스냅샷 글자는 찍지 않는다(경로·상한뿐이어도 사용자 글).
        tracing::warn!(
            run_id = %run.id,
            "실패 응답 칸 스냅샷을 읽지 못해 리포트에 싣지 않습니다"
        );
        return Ok(());
    };
    for (step_id, ff) in step_reports(db, &run.id, &snap, range).await? {
        if let Some(s) = report.steps.iter_mut().find(|s| s.step_id == step_id) {
            s.failure_fields = Some(ff);
        }
    }
    Ok(())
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
        // 메시지 칸 없는 스텝에 「다른 메시지」 표시.
        assert_eq!(
            rej(
                "B",
                1,
                ff(
                    vec![pb::FailureCode {
                        varies: true,
                        ..fcode(0, 1, None)
                    }],
                    0,
                    0
                )
            ),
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

#[cfg(test)]
mod report_tests {
    //! 리포트 붙이기(R5) — 행 픽스처 + 메모리 DB.
    use super::*;
    use crate::report::{
        FailureCodeRow, FailureFieldCounts, FailureFieldsReport, FirstMessage, MessageState,
    };
    use crate::store::metrics::{MetricRow, insert_batch_with_fields};
    use crate::store::runs::RunRow;
    use crate::store::{self, Db};

    /// 메시지 칸을 고른 스텝.
    const A: &str = "A";
    /// 코드 칸만 고른 스텝.
    const B: &str = "B";

    fn snap(k: u32) -> FailureFieldsSnapshot {
        FailureFieldsSnapshot {
            max_values: k,
            max_chars: 200,
            steps: vec![
                SnapshotStep {
                    step_id: A.into(),
                    code: "$.code".into(),
                    message: Some("$.message".into()),
                },
                SnapshotStep {
                    step_id: B.into(),
                    code: "$.err".into(),
                    message: None,
                },
            ],
        }
    }

    fn code(id: u32, count: u64, message: Option<i32>, varies: bool) -> pb::FailureCode {
        pb::FailureCode {
            code_id: id,
            count,
            message,
            varies,
        }
    }

    #[derive(Clone)]
    struct Cell {
        ts: i64,
        step: &'static str,
        worker: &'static str,
        ec: u64,
        bytes: Option<Vec<u8>>,
    }

    /// 불변식이 맞는 칸 — `rest` = [본문 없음, JSON 아님, 칸 없음, 객체·배열·null, 그 밖의 값].
    fn cell(
        ts: i64,
        step: &'static str,
        worker: &'static str,
        codes: Vec<pb::FailureCode>,
        rest: [u64; 5],
    ) -> Cell {
        let ec = codes.iter().map(|c| c.count).sum::<u64>() + rest.iter().sum::<u64>();
        let f = pb::FailureFields {
            codes,
            no_body: rest[0],
            not_json: rest[1],
            missing: rest[2],
            not_scalar: rest[3],
            other: rest[4],
        };
        Cell {
            ts,
            step,
            worker,
            ec,
            bytes: Some(f.encode_to_vec()),
        }
    }

    fn raw(
        ts: i64,
        step: &'static str,
        worker: &'static str,
        ec: u64,
        bytes: Option<Vec<u8>>,
    ) -> Cell {
        Cell {
            ts,
            step,
            worker,
            ec,
            bytes,
        }
    }

    /// (부하기, 스텝, 슬롯, 번호, 글자, 잘림)
    type Val = (&'static str, &'static str, i64, i64, &'static str, bool);

    async fn seed(
        snapshot: Option<&FailureFieldsSnapshot>,
        cells: &[Cell],
        vals: &[Val],
    ) -> (Db, RunRow) {
        let db = store::connect("sqlite::memory:").await.unwrap();
        let yaml = "version: 1\nname: ff\nsteps: []\n";
        sqlx::query(
            "INSERT INTO scenarios(id, name, yaml, created_at, updated_at, version) \
             VALUES('S-ff','ff',?,1,1,1)",
        )
        .bind(yaml)
        .execute(&db)
        .await
        .unwrap();
        let profile: crate::store::runs::Profile =
            serde_json::from_value(serde_json::json!({"vus": 1, "duration_seconds": 10})).unwrap();
        let json = snapshot.map(FailureFieldsSnapshot::to_json);
        let run = crate::store::runs::insert_run(
            &db,
            crate::store::runs::NewRun {
                scenario_id: "S-ff",
                scenario_yaml: yaml,
                profile: &profile,
                env: &serde_json::json!({}),
                label: None,
                failure_fields_snapshot: json.as_deref(),
                request_mix_snapshot: None,
            },
        )
        .await
        .unwrap();
        let rows: Vec<MetricRow> = cells
            .iter()
            .map(|c| MetricRow {
                run_id: run.id.clone(),
                ts_second: c.ts,
                step_id: c.step.into(),
                worker_id: c.worker.into(),
                count: c.ec as i64,
                error_count: c.ec as i64,
                hdr_histogram: Vec::new(),
                status_counts: "{}".into(),
                failed_hdr_histogram: None,
                failure_kinds: None,
                failure_fields: c.bytes.clone(),
            })
            .collect();
        let values: Vec<FailureValueRow> = vals
            .iter()
            .map(|&(w, s, slot, id, text, truncated)| FailureValueRow {
                run_id: run.id.clone(),
                worker_id: w.into(),
                step_id: s.into(),
                slot,
                id,
                text: text.into(),
                truncated,
            })
            .collect();
        insert_batch_with_fields(&db, &rows, &[], &values)
            .await
            .unwrap();
        (db, run)
    }

    /// 불변식(R5): 기록 있음이면 Σ 코드 + 갈래 넷 + 그 밖의 값 = 범위 안 그 스텝 error_count.
    fn assert_invariant(
        r: &FailureFieldsReport,
        cells: &[Cell],
        step: &str,
        range: Option<(i64, i64)>,
    ) {
        let Some(c) = &r.counts else { return };
        let want: u64 = cells
            .iter()
            .filter(|x| x.step == step && range.is_none_or(|(lo, hi)| x.ts >= lo && x.ts < hi))
            .map(|x| x.ec)
            .sum();
        let got = c.codes.iter().map(|r| r.count).sum::<u64>()
            + c.no_body
            + c.not_json
            + c.missing
            + c.not_scalar
            + c.other;
        assert_eq!(got, want, "invariant for {step}");
    }

    async fn report_k(
        k: u32,
        cells: &[Cell],
        vals: &[Val],
        range: Option<(i64, i64)>,
        step: &str,
    ) -> FailureFieldsReport {
        let s = snap(k);
        let (db, run) = seed(Some(&s), cells, vals).await;
        let out = step_reports(&db, &run.id, &s, range).await.unwrap();
        let r = out
            .into_iter()
            .find(|(id, _)| id == step)
            .map(|(_, r)| r)
            .expect("step report");
        assert_eq!(r.max_values, k);
        assert_eq!(r.max_chars, 200);
        assert_invariant(&r, cells, step, range);
        r
    }

    async fn report_of(cells: &[Cell], vals: &[Val], step: &str) -> FailureFieldsReport {
        report_k(100, cells, vals, None, step).await
    }

    fn counts(r: &FailureFieldsReport) -> &FailureFieldCounts {
        r.counts.as_ref().expect("recorded")
    }

    fn text(t: &str) -> MessageState {
        MessageState::Same {
            text: t.into(),
            truncated: false,
        }
    }

    fn varies_first(t: &str) -> MessageState {
        MessageState::Varies {
            first: FirstMessage::Text {
                text: t.into(),
                truncated: false,
            },
        }
    }

    fn crow(value: &str, count: u64, message: Option<MessageState>) -> FailureCodeRow {
        FailureCodeRow {
            value: value.into(),
            truncated: false,
            count,
            message,
        }
    }

    #[tokio::test]
    async fn merge_by_text_across_workers() {
        let cells = [
            cell(10, A, "w1", vec![code(0, 2, Some(0), false)], [0; 5]),
            cell(10, A, "w2", vec![code(3, 3, Some(1), false)], [0; 5]),
            cell(
                11,
                A,
                "w2",
                vec![code(3, 1, Some(1), false)],
                [1, 0, 0, 0, 0],
            ),
        ];
        let vals = [
            ("w1", A, 0, 0, "E1", false),
            ("w1", A, 1, 0, "M", false),
            ("w2", A, 0, 3, "E1", false),
            ("w2", A, 1, 1, "M", false),
        ];
        let r = report_of(&cells, &vals, A).await;
        assert_eq!(r.code_path, "$.code");
        assert_eq!(r.message_path.as_deref(), Some("$.message"));
        let c = counts(&r);
        assert_eq!(c.codes, vec![crow("E1", 6, Some(text("M")))]);
        assert_eq!(c.no_body, 1);
    }

    #[tokio::test]
    async fn same_message_is_same() {
        let cells = [
            cell(10, A, "w1", vec![code(0, 2, Some(0), false)], [0; 5]),
            cell(12, A, "w1", vec![code(0, 4, Some(0), false)], [0; 5]),
        ];
        let vals = [("w1", A, 0, 0, "E", false), ("w1", A, 1, 0, "M", true)];
        let r = report_of(&cells, &vals, A).await;
        assert_eq!(
            counts(&r).codes,
            vec![crow(
                "E",
                6,
                Some(MessageState::Same {
                    text: "M".into(),
                    truncated: true
                })
            )]
        );
    }

    #[tokio::test]
    async fn message_none_is_no_message() {
        let cells = [
            cell(10, A, "w1", vec![code(0, 2, Some(-1), false)], [0; 5]),
            cell(10, A, "w2", vec![code(5, 1, Some(-1), false)], [0; 5]),
        ];
        let vals = [("w1", A, 0, 0, "E", false), ("w2", A, 0, 5, "E", false)];
        let r = report_of(&cells, &vals, A).await;
        assert_eq!(
            counts(&r).codes,
            vec![crow("E", 3, Some(MessageState::NoMessage))]
        );
    }

    #[tokio::test]
    async fn no_message_slot_has_no_state() {
        let cells = [cell(
            10,
            B,
            "w1",
            vec![code(0, 2, None, false)],
            [0, 1, 1, 1, 1],
        )];
        let vals = [("w1", B, 0, 0, "E", false)];
        let r = report_of(&cells, &vals, B).await;
        assert_eq!(r.code_path, "$.err");
        assert_eq!(r.message_path, None);
        let c = counts(&r);
        assert_eq!(c.codes, vec![crow("E", 2, None)]);
        assert_eq!(
            (c.no_body, c.not_json, c.missing, c.not_scalar, c.other),
            (0, 1, 1, 1, 1)
        );
    }

    #[tokio::test]
    async fn varies_flag_in_any_window_is_varies() {
        let cells = [
            cell(10, A, "w1", vec![code(0, 1, Some(0), false)], [0; 5]),
            cell(11, A, "w1", vec![code(0, 3, Some(0), true)], [0; 5]),
        ];
        let vals = [("w1", A, 0, 0, "E", false), ("w1", A, 1, 0, "M", false)];
        let r = report_of(&cells, &vals, A).await;
        assert_eq!(
            counts(&r).codes,
            vec![crow("E", 4, Some(varies_first("M")))]
        );
    }

    #[tokio::test]
    async fn two_recorded_texts_across_workers_is_varies() {
        // 부하기 사이: 글자로 비교.
        let cells = [
            cell(10, A, "w1", vec![code(0, 1, Some(0), false)], [0; 5]),
            cell(11, A, "w2", vec![code(0, 1, Some(0), false)], [0; 5]),
        ];
        let vals = [
            ("w1", A, 0, 0, "E", false),
            ("w1", A, 1, 0, "M1", false),
            ("w2", A, 0, 0, "E", false),
            ("w2", A, 1, 0, "M2", false),
        ];
        let r = report_of(&cells, &vals, A).await;
        assert_eq!(
            counts(&r).codes,
            vec![crow("E", 2, Some(varies_first("M1")))]
        );
        // 같은 부하기 안: 다른 번호 = 다른 글자.
        let cells = [
            cell(10, A, "w1", vec![code(0, 1, Some(0), false)], [0; 5]),
            cell(11, A, "w1", vec![code(0, 1, Some(1), false)], [0; 5]),
        ];
        let vals = [
            ("w1", A, 0, 0, "E", false),
            ("w1", A, 1, 0, "M1", false),
            ("w1", A, 1, 1, "M2", false),
        ];
        let r = report_of(&cells, &vals, A).await;
        assert_eq!(
            counts(&r).codes,
            vec![crow("E", 2, Some(varies_first("M1")))]
        );
        // 메시지 없음도 하나의 값.
        let cells = [
            cell(10, A, "w1", vec![code(0, 1, Some(-1), false)], [0; 5]),
            cell(11, A, "w2", vec![code(0, 1, Some(0), false)], [0; 5]),
        ];
        let vals = [
            ("w1", A, 0, 0, "E", false),
            ("w2", A, 0, 0, "E", false),
            ("w2", A, 1, 0, "M", false),
        ];
        let r = report_of(&cells, &vals, A).await;
        assert_eq!(
            counts(&r).codes,
            vec![crow(
                "E",
                2,
                Some(MessageState::Varies {
                    first: FirstMessage::NoMessage
                })
            )]
        );
    }

    #[tokio::test]
    async fn recorded_and_unrecorded_same_worker_is_varies() {
        let cells = [
            cell(10, A, "w1", vec![code(0, 1, Some(0), false)], [0; 5]),
            cell(11, A, "w1", vec![code(0, 1, Some(-2), false)], [0; 5]),
        ];
        let vals = [("w1", A, 0, 0, "E", false), ("w1", A, 1, 0, "M", false)];
        let r = report_of(&cells, &vals, A).await;
        assert_eq!(
            counts(&r).codes,
            vec![crow("E", 2, Some(varies_first("M")))]
        );
        // 기록 못 함이 먼저 — 처음 받은 것 = 기록 못 함.
        let cells = [
            cell(10, A, "w1", vec![code(0, 1, Some(-2), false)], [0; 5]),
            cell(11, A, "w1", vec![code(0, 1, Some(-1), false)], [0; 5]),
        ];
        let vals = [("w1", A, 0, 0, "E", false)];
        let r = report_of(&cells, &vals, A).await;
        assert_eq!(
            counts(&r).codes,
            vec![crow(
                "E",
                2,
                Some(MessageState::Varies {
                    first: FirstMessage::Unrecorded
                })
            )]
        );
    }

    #[tokio::test]
    async fn unrecorded_on_one_worker_is_unknown_not_varies() {
        let cells = [
            cell(10, A, "w1", vec![code(0, 2, Some(-2), false)], [0; 5]),
            cell(11, A, "w2", vec![code(4, 1, Some(0), false)], [0; 5]),
        ];
        let vals = [
            ("w1", A, 0, 0, "E", false),
            ("w2", A, 0, 4, "E", false),
            ("w2", A, 1, 0, "X", false),
        ];
        let r = report_of(&cells, &vals, A).await;
        assert_eq!(
            counts(&r).codes,
            vec![crow("E", 3, Some(MessageState::Unknown))]
        );
        // 기록 못 함만 있어도 알 수 없음.
        let cells = [cell(10, A, "w1", vec![code(0, 2, Some(-2), false)], [0; 5])];
        let vals = [("w1", A, 0, 0, "E", false)];
        let r = report_of(&cells, &vals, A).await;
        assert_eq!(
            counts(&r).codes,
            vec![crow("E", 2, Some(MessageState::Unknown))]
        );
    }

    #[tokio::test]
    async fn first_message_is_earliest_window() {
        // 가장 이른 초가 이긴다(부하기 id가 뒤여도).
        let cells = [
            cell(9, A, "w2", vec![code(0, 1, Some(0), false)], [0; 5]),
            cell(10, A, "w1", vec![code(0, 1, Some(0), false)], [0; 5]),
        ];
        let vals = [
            ("w1", A, 0, 0, "E", false),
            ("w1", A, 1, 0, "M1", false),
            ("w2", A, 0, 0, "E", false),
            ("w2", A, 1, 0, "M2", false),
        ];
        let r = report_of(&cells, &vals, A).await;
        assert_eq!(
            counts(&r).codes,
            vec![crow("E", 2, Some(varies_first("M2")))]
        );
        // 같은 초면 부하기 id 오름차순.
        let cells = [
            cell(10, A, "w2", vec![code(0, 1, Some(0), false)], [0; 5]),
            cell(10, A, "w1", vec![code(0, 1, Some(0), false)], [0; 5]),
        ];
        let r = report_of(&cells, &vals, A).await;
        assert_eq!(
            counts(&r).codes,
            vec![crow("E", 2, Some(varies_first("M1")))]
        );
    }

    #[tokio::test]
    async fn null_row_with_errors_makes_step_unrecorded() {
        let cells = [
            cell(10, A, "w1", vec![code(0, 2, Some(-1), false)], [0; 5]),
            raw(11, A, "w2", 3, None),
        ];
        let vals = [("w1", A, 0, 0, "E", false)];
        let r = report_of(&cells, &vals, A).await;
        assert_eq!(r.counts, None);
        assert_eq!(r.message_path.as_deref(), Some("$.message"));
    }

    #[tokio::test]
    async fn null_row_without_errors_is_fine() {
        let cells = [
            raw(9, A, "w1", 0, None),
            cell(10, A, "w1", vec![code(0, 2, Some(-1), false)], [0; 5]),
            raw(11, A, "w2", 0, None),
        ];
        let vals = [("w1", A, 0, 0, "E", false)];
        let r = report_of(&cells, &vals, A).await;
        assert_eq!(
            counts(&r).codes,
            vec![crow("E", 2, Some(MessageState::NoMessage))]
        );
        // 실패가 하나도 없는 스텝 — 빈 기록.
        let r = report_of(&[raw(9, B, "w1", 0, None)], &[], B).await;
        assert_eq!(
            r.counts,
            Some(FailureFieldCounts {
                codes: vec![],
                no_body: 0,
                not_json: 0,
                missing: 0,
                not_scalar: 0,
                other: 0,
            })
        );
    }

    #[tokio::test]
    async fn unknown_id_makes_step_unrecorded() {
        // 코드 번호가 사전에 없음.
        let cells = [cell(
            10,
            A,
            "w1",
            vec![code(0, 1, Some(-1), false), code(1, 1, Some(-1), false)],
            [0; 5],
        )];
        let vals = [("w1", A, 0, 0, "E", false)];
        assert_eq!(report_of(&cells, &vals, A).await.counts, None);
        // 메시지 번호가 사전에 없음.
        let cells = [cell(10, A, "w1", vec![code(0, 1, Some(2), false)], [0; 5])];
        assert_eq!(report_of(&cells, &vals, A).await.counts, None);
        // 다른 부하기의 같은 번호는 대신 쓰지 않는다.
        let cells = [cell(10, A, "w2", vec![code(0, 1, Some(-1), false)], [0; 5])];
        assert_eq!(report_of(&cells, &vals, A).await.counts, None);
        // 다른 스텝의 같은 번호도.
        let cells = [cell(10, B, "w1", vec![code(0, 1, None, false)], [0; 5])];
        assert_eq!(report_of(&cells, &vals, B).await.counts, None);
    }

    #[tokio::test]
    async fn unknown_later_message_id_makes_step_unrecorded() {
        // 처음 번호 0은 사전에 있고, 뒤 창의 번호 1은 없다 — 「여러 가지」가 아니라 기록 없음.
        let cells = [
            cell(10, A, "w1", vec![code(0, 1, Some(0), false)], [0; 5]),
            cell(11, A, "w1", vec![code(0, 1, Some(1), false)], [0; 5]),
        ];
        let vals = [("w1", A, 0, 0, "E", false), ("w1", A, 1, 0, "M", false)];
        assert_eq!(report_of(&cells, &vals, A).await.counts, None);
        // 셋째 번호(같은 창 안 처음·기록과 다름)도 확인한다.
        let cells = [
            cell(10, A, "w1", vec![code(0, 1, Some(0), false)], [0; 5]),
            cell(11, A, "w1", vec![code(0, 1, Some(0), false)], [0; 5]),
            cell(12, A, "w1", vec![code(0, 1, Some(2), false)], [0; 5]),
        ];
        assert_eq!(report_of(&cells, &vals, A).await.counts, None);
        // 둘 다 사전에 있으면 「여러 가지」.
        let cells = [
            cell(10, A, "w1", vec![code(0, 1, Some(0), false)], [0; 5]),
            cell(11, A, "w1", vec![code(0, 1, Some(1), false)], [0; 5]),
        ];
        let vals = [
            ("w1", A, 0, 0, "E", false),
            ("w1", A, 1, 0, "M", false),
            ("w1", A, 1, 1, "N", false),
        ];
        let c = report_of(&cells, &vals, A).await.counts.expect("counts");
        assert!(matches!(
            c.codes[0].message,
            Some(crate::report::MessageState::Varies { .. })
        ));
    }

    #[tokio::test]
    async fn sum_mismatch_row_makes_step_unrecorded() {
        let good = cell(10, A, "w1", vec![code(0, 2, Some(-1), false)], [0; 5]);
        let mut bad = cell(11, A, "w1", vec![code(0, 2, Some(-1), false)], [0; 5]);
        bad.ec = 3;
        let vals = [("w1", A, 0, 0, "E", false)];
        assert_eq!(report_of(&[good.clone(), bad], &vals, A).await.counts, None);
        // 풀 수 없는 바이트.
        let junk = raw(11, A, "w1", 1, Some(vec![0xff, 0xff, 0xff]));
        assert_eq!(
            report_of(&[good.clone(), junk], &vals, A).await.counts,
            None
        );
        // 메시지 칸을 고른 스텝에 메시지 참조가 없는 항목 / 범위 밖 메시지 참조.
        let shape = cell(11, A, "w1", vec![code(0, 1, None, false)], [0; 5]);
        assert_eq!(
            report_of(&[good.clone(), shape], &vals, A).await.counts,
            None
        );
        let neg = cell(11, A, "w1", vec![code(0, 1, Some(-3), false)], [0; 5]);
        assert_eq!(report_of(&[good, neg], &vals, A).await.counts, None);
    }

    #[tokio::test]
    async fn follows_range() {
        let cells = [
            raw(5, A, "w1", 2, None),
            cell(10, A, "w1", vec![code(0, 2, Some(-1), false)], [0; 5]),
            cell(
                11,
                A,
                "w1",
                vec![code(0, 3, Some(-1), false)],
                [0, 0, 1, 0, 0],
            ),
            cell(12, A, "w1", vec![code(0, 7, Some(-1), false)], [0; 5]),
        ];
        let vals = [("w1", A, 0, 0, "E", false)];
        let r = report_k(100, &cells, &vals, Some((10, 12)), A).await;
        let c = counts(&r);
        assert_eq!(c.codes, vec![crow("E", 5, Some(MessageState::NoMessage))]);
        assert_eq!(c.missing, 1);
        // 전체 기준이면 범위 밖 NULL 행 때문에 기록 없음.
        assert_eq!(report_k(100, &cells, &vals, None, A).await.counts, None);
    }

    #[tokio::test]
    async fn top_k_after_merge_moves_rest_to_other() {
        let cells = [
            cell(
                10,
                B,
                "w1",
                vec![code(0, 5, None, false), code(1, 2, None, false)],
                [0, 0, 0, 0, 2],
            ),
            cell(
                10,
                B,
                "w2",
                vec![code(0, 1, None, false), code(1, 1, None, false)],
                [0; 5],
            ),
        ];
        let vals = [
            ("w1", B, 0, 0, "E1", false),
            ("w1", B, 0, 1, "E2", false),
            ("w2", B, 0, 0, "E3", false),
            ("w2", B, 0, 1, "E2", false),
        ];
        let r = report_k(2, &cells, &vals, None, B).await;
        let c = counts(&r);
        assert_eq!(c.codes, vec![crow("E1", 5, None), crow("E2", 3, None)]);
        assert_eq!(c.other, 3);
    }

    #[tokio::test]
    async fn sort_ties_by_text() {
        let cells = [cell(
            10,
            B,
            "w1",
            vec![
                code(0, 2, None, false),
                code(1, 2, None, false),
                code(2, 2, None, false),
                code(3, 3, None, false),
            ],
            [0; 5],
        )];
        let vals = [
            ("w1", B, 0, 0, "b", false),
            ("w1", B, 0, 1, "a", true),
            ("w1", B, 0, 2, "a", false),
            ("w1", B, 0, 3, "c", false),
        ];
        let r = report_of(&cells, &vals, B).await;
        let got: Vec<(&str, bool, u64)> = counts(&r)
            .codes
            .iter()
            .map(|c| (c.value.as_str(), c.truncated, c.count))
            .collect();
        assert_eq!(
            got,
            vec![
                ("c", false, 3),
                ("a", false, 2),
                ("a", true, 2),
                ("b", false, 2)
            ]
        );
    }

    fn report_with_steps(run: &RunRow, steps: &[&str]) -> crate::report::ReportJson {
        let rows: Vec<crate::store::metrics::WindowWithHdr> = steps
            .iter()
            .map(|s| crate::store::metrics::WindowWithHdr {
                ts_second: 10,
                step_id: (*s).into(),
                worker_id: "w1".into(),
                count: 1,
                error_count: 1,
                status_counts: "{}".into(),
                hdr_histogram: Vec::new(),
                failed_hdr_histogram: None,
                failure_kinds: None,
            })
            .collect();
        crate::report::build_report(
            run,
            &run.scenario_yaml,
            &rows,
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            &crate::stair::StairInputs::default(),
            &[],
            None,
            None,
            None,
        )
    }

    #[tokio::test]
    async fn no_snapshot_reads_nothing() {
        let (db, run) = seed(None, &[], &[]).await;
        let mut report = report_with_steps(&run, &[A]);
        let before = serde_json::to_string(&report).unwrap();
        sqlx::query("DROP TABLE run_failure_field_values")
            .execute(&db)
            .await
            .unwrap();
        sqlx::query("DROP TABLE run_metrics")
            .execute(&db)
            .await
            .unwrap();
        attach_failure_fields(&db, &run, None, &mut report)
            .await
            .unwrap();
        assert_eq!(serde_json::to_string(&report).unwrap(), before);
        let v = serde_json::to_value(&report).unwrap();
        assert!(
            !v["steps"][0]
                .as_object()
                .unwrap()
                .contains_key("failure_fields")
        );
        // 되돌려 확인: 스냅샷이 있으면 같은 DB에서 읽으려다 실패한다.
        let mut with = run.clone();
        with.failure_fields_snapshot = Some(snap(100).to_json());
        assert!(
            attach_failure_fields(&db, &with, None, &mut report)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn attach_sets_only_snapshot_steps() {
        let s = snap(100);
        let cells = [cell(10, A, "w1", vec![code(0, 1, Some(-1), false)], [0; 5])];
        let vals = [("w1", A, 0, 0, "E", false)];
        let (db, run) = seed(Some(&s), &cells, &vals).await;
        let mut report = report_with_steps(&run, &[A, "C"]);
        attach_failure_fields(&db, &run, None, &mut report)
            .await
            .unwrap();
        let a = report.steps.iter().find(|x| x.step_id == A).unwrap();
        assert_eq!(
            a.failure_fields
                .as_ref()
                .and_then(|f| f.counts.as_ref())
                .map(|c| c.codes.len()),
            Some(1)
        );
        let c = report.steps.iter().find(|x| x.step_id == "C").unwrap();
        assert!(c.failure_fields.is_none());
        // 읽지 못하는 스냅샷 글자 = 옛 run.
        let mut broken = run.clone();
        broken.failure_fields_snapshot = Some("not json".into());
        let mut r2 = report_with_steps(&run, &[A]);
        attach_failure_fields(&db, &broken, None, &mut r2)
            .await
            .unwrap();
        assert!(r2.steps[0].failure_fields.is_none());
    }

    #[tokio::test]
    async fn invariant_holds() {
        // 갈래 다섯 + 여러 부하기·초 + K 자르기 — 기록 있음이면 합이 맞는다(assert_invariant).
        let cells = [
            cell(
                10,
                B,
                "w1",
                vec![
                    code(0, 4, None, false),
                    code(1, 2, None, false),
                    code(2, 1, None, false),
                ],
                [1, 2, 3, 4, 5],
            ),
            cell(11, B, "w2", vec![code(0, 9, None, false)], [0, 0, 0, 0, 1]),
            raw(12, B, "w1", 0, None),
            cell(13, B, "w1", vec![code(2, 6, None, false)], [2, 0, 0, 0, 0]),
        ];
        let vals = [
            ("w1", B, 0, 0, "x", false),
            ("w1", B, 0, 1, "y", false),
            ("w1", B, 0, 2, "z", false),
            ("w2", B, 0, 0, "q", false),
        ];
        for k in [1, 2, 3, 4, 100] {
            for range in [None, Some((10, 12)), Some((11, 14)), Some((13, 14))] {
                let r = report_k(k, &cells, &vals, range, B).await;
                let c = counts(&r);
                assert!(c.codes.len() <= k as usize, "k={k}");
                for w in c.codes.windows(2) {
                    assert!(w[0].count >= w[1].count);
                }
            }
        }
    }
}
