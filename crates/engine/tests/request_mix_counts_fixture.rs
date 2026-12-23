//! 횟수표 공용 픽스처 — 화면(`ui/src/components/run/mix/mixTable.ts`)의 테스트가 같은 파일을 읽는다.

use handicap_engine::Scenario;
use handicap_engine::request_mix::{Counts, StepCounts, step_counts};
use serde_json::{Value, json};

fn as_json(table: &StepCounts) -> Value {
    let flows: Vec<Value> = table
        .flows
        .iter()
        .map(|f| json!({ "name": f.name, "needs_flow_row": f.needs_flow_row }))
        .collect();
    let steps: Vec<Value> = table
        .steps
        .iter()
        .map(|s| match &s.counts {
            Counts::PerFlow(counts) => json!({ "id": s.id, "counts": counts }),
            Counts::Conditional => json!({ "id": s.id, "uncounted": "conditional" }),
            Counts::Never => json!({ "id": s.id, "uncounted": "never" }),
        })
        .collect();
    json!({ "flows": flows, "needs_start_row": table.needs_start_row, "steps": steps })
}

#[test]
fn counts_match_the_shared_fixture() {
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("fixtures/request_mix_counts.json")).unwrap();
    assert_eq!(cases.len(), 11);
    for case in &cases {
        let name = case["name"].as_str().unwrap();
        let scenario = Scenario::from_yaml(case["yaml"].as_str().unwrap())
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(as_json(&step_counts(&scenario)), case["expect"], "{name}");
    }
}
