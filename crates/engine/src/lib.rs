pub mod aggregator;
pub mod blank_guard;
mod cast;
pub mod charset;
pub mod checks;
pub mod condition;
mod conn_counter;
mod conn_timing;
pub mod dataset;
pub mod error;
pub mod error_kind;
pub mod executor;
pub mod extract;
pub mod extract_path;
mod extract_regex;
pub mod failure_fields;
mod flush_progress;
mod genvars;
mod iter_vars;
pub mod json_unwrap;
mod lanes;
pub mod latency_basis;
pub mod mix;
mod open_loop_counters;
pub mod pacing;
pub mod percentiles;
mod reqgen;
pub mod request_mix;
pub mod run_clock;
pub mod runner;
pub mod scenario;
mod section;
mod setup_bundle;
mod setup_runner;
pub mod status_rule;
pub mod template;
pub mod text_guard;
pub mod trace;

/// 로그 필터에 더하는 지시문. 쿠키 라이브러리(`cookie_store` 0.22.1)는 `Secure`가 아닌 쿠키를 값까지
/// `debug!`로 찍으므로(`RUST_LOG=debug`에서 세션 쿠키가 로그에 남는다) `info`로 묶는다. 찍는 모듈은
/// `cookie_store::cookie_store` 하나이고, 더 좁은 지시문이 이기므로 그 모듈도 따로 묶는다.
/// 로그 구독자를 설치하는 곳(컨트롤러·부하기·TUI)이 쓴다.
pub const QUIET_COOKIE_LOG: &[&str] = &["cookie_store=info", "cookie_store::cookie_store=info"];

pub use aggregator::{
    ActiveVuSample, Aggregator, BranchStat, ErrorKindStat, GroupStat, LOOP_EXIT_PASS_CAP,
    LOOP_SPLIT_PASS_SAMPLE_CAP, LoopExitOutcome, LoopExitStat, LoopSplitClass, LoopStat,
    PHASE_LOOP_CUT, PHASE_LOOP_CUT_ERR, PHASE_LOOP_FINAL, PHASE_LOOP_FINAL_ERR, PHASE_LOOP_RETRY,
    PHASE_LOOP_RETRY_ERR, PhaseStat, StepWindow,
};
pub use blank_guard::{BLOCKED_ERROR, BlankTable, Blocked};
pub use charset::ResponseCharset;
pub use checks::{
    BodyCheck, BodyCheckSpec, CheckOp, CheckValue, ValueKind, prepare_scenario_steps,
    steps_have_body_checks, steps_need_charset,
};
pub use condition::{BranchEval, LeafEval, eval_condition, explain_branches};
pub use dataset::{BindingPolicy, DataSet};
pub use error::{EngineError, Result, log_safe_text};
pub use error_kind::{ErrorKind, classify_send_error};
pub use executor::{
    ErrorClass, ExecOutcome, ExtractMode, VuClient, execute_step, execute_step_traced,
    execute_step_traced_with, execute_step_with,
};
pub use extract::{
    Filled, ResponseFacts, StrictOutcome, evaluate as evaluate_extracts, evaluate_lenient,
    evaluate_with_defaults, fill_missing_extracts, has_default,
};
pub use extract_path::ExtractPath;
pub use failure_fields::{
    CodeCell, FailureFieldLimits, FailureFieldValue, FailureFields, FailureFieldsSpec, FieldSource,
    MsgRef, Slot, WindowFields, collect_failure_fields, steps_have_failure_fields,
};
pub use genvars::{
    GenSpec, PICK_ARRAY_MAX_LEN, POSITIONS_MAX_CHARS, PickArrayGen, RandomIntGen, RandomStringGen,
    Refresh, VarDecl, parse_positions, seed_iter_vars,
};
pub use lanes::ConnectionMode;
pub use latency_basis::LatencyBasis;
pub use pacing::{PaceOutcome, ThinkTime, pace};
pub use run_clock::RunClock;
pub use runner::{
    ConnectionSecond, MetricFlush, OpenLoopSecond, RampDown, RunPlan, Stage, run_scenario,
    run_scenario_open_loop, run_scenario_request_mix, run_scenario_vu_curve,
};
pub use scenario::{
    Assertion, Body, Branch, CompareOp, Condition, CookieJarMode, ElifBranch, Flow, HttpMethod,
    HttpStep, IfStep, LoopStep, MixStep, ParallelStep, Request, Scenario, SetupSection,
    StatusExpect, Step,
};
pub use section::{
    SECTION_FIXED_FAILURE_KINDS, Section, SectionOutcome, SectionRun, SectionStats,
    SectionStepStat, SharedSectionStats, is_section_failure_kind,
};
pub use setup_bundle::{SetCookie, SetupBundle, names_kept_for_main, setup_used_names};
pub use setup_runner::{SetupRunOutcome, SetupRunner};
pub use status_rule::{
    StatusVerdict, has_body_checks, judge_status, status_error_text, status_unchecked,
};
pub use template::{TemplateContext, render, render_collecting, render_lenient};
pub use trace::{
    BlockedInfo, FlowTrace, HttpTrace, MAX_FLOW_VARS_BYTES, RowTrace, RowsTrace, ScenarioTrace,
    StepKind, StepTrace, TraceOptions, TracedRequest, TracedResponse, trace_scenario,
    trace_scenario_rows, trace_scenario_with_seed,
};
