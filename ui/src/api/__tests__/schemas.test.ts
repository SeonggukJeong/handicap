import { describe, expect, it } from "vitest";
import {
  CriteriaSchema,
  IfBreakdownSchema,
  InsightSchema,
  NarrativeSchema,
  ProfileSchema,
  LatencyStatsSchema,
  ReportBasisSchema,
  ReportStepSchema,
  WorkerBreakdownSchema,
  ReportRunSchema,
  ReportSchema,
  ReportSummarySchema,
  ReportWindowSchema,
  SecondLatencySchema,
  reportStatusRule,
  reportLatencyRule,
  RunSchema,
  ScheduleEventSchema,
  StageSchema,
  ValidityReasonSchema,
  ValiditySchema,
  VerdictSchema,
} from "../schemas";

describe("ReportSchema", () => {
  it("parses a minimal valid bundle", () => {
    const sample = {
      run: {
        id: "R1",
        scenario_id: "S1",
        status: "completed",
        profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 2 },
        env: {},
        started_at: 100,
        ended_at: 102,
        created_at: 99,
      },
      scenario_yaml: "version: 1\nname: x\nsteps: []\n",
      summary: {
        count: 10,
        errors: 1,
        rps: 5.0,
        duration_seconds: 2,
        mean_ms: 30,
        p50_ms: 10,
        p95_ms: 50,
        p99_ms: 90,
      },
      windows: [
        {
          ts_second: 100,
          step_id: "stepA",
          count: 5,
          error_count: 0,
          status_counts: { "200": 5 },
          p50_ms: 10,
          p95_ms: 20,
          p99_ms: 30,
          n: 5,
        },
      ],
      steps: [
        {
          step_id: "stepA",
          count: 5,
          error_count: 0,
          status_counts: { "200": 5 },
          p50_ms: 10,
          p95_ms: 20,
          p99_ms: 30,
        },
      ],
      status_distribution: { "200": 9, "500": 1 },
      dropped: 0,
    };
    expect(() => ReportSchema.parse(sample)).not.toThrow();
  });

  it("rejects extra top-level keys (strict)", () => {
    const sample = { foo: 1 };
    expect(() => ReportSchema.parse(sample)).toThrow();
  });

  // usage-fixes 2c: 서버가 마지막 보고를 기다리는 중이면 `reports_pending: true`를 보낸다
  // (아니면 키 생략). `.strict()`라 스키마에 없으면 리포트 전체가 깨진다.
  describe("reports_pending", () => {
    const base = {
      run: {
        id: "R1",
        scenario_id: "S1",
        status: "aborted",
        profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 2 },
        env: {},
        started_at: 100,
        ended_at: 102,
        created_at: 99,
      },
      scenario_yaml: "version: 1\nname: x\nsteps: []\n",
      summary: {
        count: 10,
        errors: 1,
        rps: 5,
        duration_seconds: 2,
        mean_ms: 10,
        p50_ms: 10,
        p95_ms: 20,
        p99_ms: 30,
      },
      windows: [],
      steps: [],
      status_distribution: {},
      dropped: 0,
    };

    it("accepts reports_pending: true", () => {
      expect(ReportSchema.parse({ ...base, reports_pending: true }).reports_pending).toBe(true);
    });

    it("accepts a report without the key", () => {
      expect(ReportSchema.parse(base).reports_pending).toBeUndefined();
    });

    it("rejects reports_pending: false (the server omits the key instead)", () => {
      expect(ReportSchema.safeParse({ ...base, reports_pending: false }).success).toBe(false);
    });
  });
});

describe("if_breakdown schema", () => {
  it("parses an IfBreakdown entry", () => {
    const parsed = IfBreakdownSchema.parse({
      step_id: "if1",
      branches: [
        { branch: "then", count: 930 },
        { branch: "none", count: 0 },
      ],
    });
    expect(parsed.branches).toHaveLength(2);
    expect(parsed.branches[0].branch).toBe("then");
  });

  it("accepts a report carrying if_breakdown", () => {
    const report = {
      run: {
        id: "r",
        scenario_id: "s",
        status: "completed",
        profile: {},
        env: {},
        started_at: 1,
        ended_at: 2,
        created_at: 0,
      },
      scenario_yaml: "version: 1\nname: x\nsteps: []\n",
      summary: {
        count: 0,
        errors: 0,
        rps: 0,
        duration_seconds: 0,
        mean_ms: 0,
        p50_ms: 0,
        p95_ms: 0,
        p99_ms: 0,
      },
      windows: [],
      steps: [],
      status_distribution: {},
      dropped: 0,
      if_breakdown: [{ step_id: "if1", branches: [{ branch: "then", count: 1 }] }],
    };
    const parsed = ReportSchema.parse(report);
    expect(parsed.if_breakdown?.[0].step_id).toBe("if1");
  });
});

describe("RunSchema.message", () => {
  const base = {
    id: "R1",
    scenario_id: "S1",
    scenario_yaml: "version: 1\nname: t\nsteps: []\n",
    status: "failed" as const,
    profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 2 },
    env: {},
    started_at: 100,
    ended_at: 102,
    created_at: 99,
  };

  it("accepts a non-empty message string", () => {
    const parsed = RunSchema.parse({ ...base, message: "boom" });
    expect(parsed.message).toBe("boom");
  });

  it("accepts an explicit null message", () => {
    const parsed = RunSchema.parse({ ...base, message: null });
    expect(parsed.message).toBeNull();
  });

  it("accepts an absent message field (backward compat)", () => {
    const parsed = RunSchema.parse(base);
    expect(parsed.message).toBeUndefined();
  });
});

describe("RunSchema.label", () => {
  // RunResponse.label is a plain Option<String> — None serializes to null
  // (no skip_serializing_if), so RunSchema must accept null (.nullish()), like
  // .message above.
  const base = {
    id: "R1",
    scenario_id: "S1",
    scenario_yaml: "version: 1\nname: t\nsteps: []\n",
    status: "completed" as const,
    profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 2 },
    env: {},
    started_at: 100,
    ended_at: 102,
    created_at: 99,
  };

  it("accepts a non-empty label string", () => {
    const parsed = RunSchema.parse({ ...base, label: "커넥션 풀 2배 후" });
    expect(parsed.label).toBe("커넥션 풀 2배 후");
  });

  it("accepts an explicit null label", () => {
    const parsed = RunSchema.parse({ ...base, label: null });
    expect(parsed.label).toBeNull();
  });

  it("accepts an absent label field (backward compat)", () => {
    const parsed = RunSchema.parse(base);
    expect(parsed.label).toBeUndefined();
  });
});

describe("ReportRunSchema.label", () => {
  // ReportRun.label is #[serde(default, skip_serializing_if)] — omitted (not
  // null) when there's no label, so ReportRunSchema must use .optional() (not
  // .nullish()). ReportRunSchema is .strict(), so BEFORE this key is added,
  // parsing a payload that carries the key fails (RED signal, task-5-brief).
  const base = {
    id: "R1",
    scenario_id: "S1",
    status: "completed",
    profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 2 },
    env: {},
    started_at: 100,
    ended_at: 102,
    created_at: 99,
  };

  it("accepts an absent label field (unlabeled run)", () => {
    const parsed = ReportRunSchema.parse(base);
    expect(parsed.label).toBeUndefined();
  });

  it("accepts a present label field (labeled run)", () => {
    const parsed = ReportRunSchema.parse({ ...base, label: "커넥션 풀 2배 후" });
    expect(parsed.label).toBe("커넥션 풀 2배 후");
  });
});

describe("ReportRunSchema.status_rule", () => {
  const base = {
    id: "R1",
    scenario_id: "S1",
    status: "completed",
    profile: { vus: 1 },
    env: {},
    started_at: 100,
    ended_at: 102,
    created_at: 99,
  };
  it("accepts the server shape with status_rule 2 under .strict()", () => {
    expect(ReportRunSchema.parse({ ...base, status_rule: 2 }).status_rule).toBe(2);
  });
  it("rejects an unknown rule number", () => {
    expect(ReportRunSchema.safeParse({ ...base, status_rule: 3 }).success).toBe(false);
  });
  it("reportStatusRule: absent -> 1, 1 -> 1, 2 -> 2", () => {
    expect(reportStatusRule({ run: ReportRunSchema.parse(base) })).toBe(1);
    expect(reportStatusRule({ run: ReportRunSchema.parse({ ...base, status_rule: 1 }) })).toBe(1);
    expect(reportStatusRule({ run: ReportRunSchema.parse({ ...base, status_rule: 2 }) })).toBe(2);
  });
});

describe("ReportRunSchema.latency_rule", () => {
  const base = {
    id: "R1",
    scenario_id: "S1",
    status: "completed",
    profile: { vus: 1 },
    env: {},
    started_at: 100,
    ended_at: 102,
    created_at: 99,
  };
  it("accepts latency_rule 2 under .strict()", () => {
    expect(ReportRunSchema.parse({ ...base, latency_rule: 2 }).latency_rule).toBe(2);
  });
  it("rejects an unknown rule number", () => {
    expect(ReportRunSchema.safeParse({ ...base, latency_rule: 3 }).success).toBe(false);
  });
  it("accepts a missing key", () => {
    expect(ReportRunSchema.safeParse(base).success).toBe(true);
  });
  it("reportLatencyRule: absent -> 1, 1 -> 1, 2 -> 2", () => {
    expect(reportLatencyRule({ run: ReportRunSchema.parse(base) })).toBe(1);
    expect(reportLatencyRule({ run: ReportRunSchema.parse({ ...base, latency_rule: 1 }) })).toBe(1);
    expect(reportLatencyRule({ run: ReportRunSchema.parse({ ...base, latency_rule: 2 }) })).toBe(2);
  });
});

describe("ProfileSchema.criteria", () => {
  it("carries criteria, undefined when absent", () => {
    const p = ProfileSchema.parse({
      vus: 1,
      duration_seconds: 2,
      criteria: { max_p95_ms: 500, max_error_rate: 0.01 },
    });
    expect(p.criteria?.max_p95_ms).toBe(500);
    expect(ProfileSchema.parse({ vus: 1, duration_seconds: 2 }).criteria).toBeUndefined();
  });
});

describe("ProfileSchema null tolerance (server serializes None as null)", () => {
  it("accepts null for target_rps/max_in_flight/think_time/think_seed", () => {
    // The controller store Profile uses #[serde(default)] WITHOUT skip_serializing_if
    // on these Option fields, so None serializes to null in run-create / get-run
    // responses. ProfileSchema must accept null (.nullish()), else every run's
    // response fails to parse. (Regression: closed-loop + open-loop both hit this.)
    const p = ProfileSchema.parse({
      vus: 1,
      duration_seconds: 1,
      ramp_up_seconds: 0,
      loop_breakdown_cap: 0,
      http_timeout_seconds: 30,
      data_binding: null,
      criteria: null,
      think_time: null,
      think_seed: null,
      target_rps: null,
      max_in_flight: null,
    });
    expect(p.target_rps).toBeNull();
    expect(p.max_in_flight).toBeNull();
    expect(p.think_time).toBeNull();
    expect(p.think_seed).toBeNull();
  });
});

describe("ProfileSchema.stages", () => {
  it("ProfileSchema parses stages and treats absent as undefined", () => {
    const p = ProfileSchema.parse({
      vus: 0,
      duration_seconds: 0,
      max_in_flight: 50,
      stages: [
        { target: 200, duration_seconds: 30 },
        { target: 0, duration_seconds: 30 },
      ],
    });
    expect(p.stages).toHaveLength(2);
    expect(p.stages?.[0].target).toBe(200);
    expect(p.stages?.[1].target).toBe(0);
    expect(p.stages?.[1].duration_seconds).toBe(30);
    const p2 = ProfileSchema.parse({ vus: 1, duration_seconds: 10 });
    expect(p2.stages).toBeUndefined();
  });

  it("StageSchema rejects out-of-range target and zero duration", () => {
    expect(() => StageSchema.parse({ target: -1, duration_seconds: 1 })).toThrow();
    expect(() => StageSchema.parse({ target: 1_000_001, duration_seconds: 1 })).toThrow();
    expect(() => StageSchema.parse({ target: 200, duration_seconds: 0 })).toThrow();
    expect(StageSchema.parse({ target: 0, duration_seconds: 1 }).target).toBe(0);
  });
});

describe("ReportSchema.verdict", () => {
  const base = {
    run: {
      id: "r1",
      scenario_id: "s1",
      status: "completed",
      profile: {},
      env: {},
      started_at: 100,
      ended_at: 102,
      created_at: 99,
    },
    scenario_yaml: "version: 1\nname: x\nsteps: []\n",
    summary: {
      count: 0,
      errors: 0,
      rps: 0,
      duration_seconds: 0,
      mean_ms: 0,
      p50_ms: 0,
      p95_ms: 0,
      p99_ms: 0,
    },
    windows: [],
    steps: [],
    status_distribution: {},
    dropped: 0,
  };

  it("tolerates absence of verdict", () => {
    expect(ReportSchema.parse(base).verdict).toBeUndefined();
  });

  it("accepts verdict and parses criteria array", () => {
    const withV = ReportSchema.parse({
      ...base,
      verdict: {
        passed: false,
        criteria: [
          { metric: "p95_ms", direction: "max", threshold: 500, actual: 800, passed: false },
        ],
      },
    });
    expect(withV.verdict?.passed).toBe(false);
    expect(withV.verdict?.criteria[0].metric).toBe("p95_ms");
  });

  it("keeps capped: true on a criterion row (not silently dropped)", () => {
    const v = VerdictSchema.parse({
      passed: false,
      criteria: [
        {
          metric: "max_ms",
          direction: "max",
          threshold: 10000,
          actual: 60000,
          passed: false,
          capped: true,
        },
      ],
    });
    expect(v.criteria[0].capped).toBe(true);
    const plain = VerdictSchema.parse({
      passed: true,
      criteria: [{ metric: "rps", direction: "min", threshold: 1, actual: 2, passed: true }],
    });
    expect(plain.criteria[0].capped).toBeUndefined();
  });

  it("VerdictSchema is exported and parses standalone", () => {
    const v = VerdictSchema.parse({
      passed: true,
      criteria: [{ metric: "rps", direction: "min", threshold: 100, actual: 200, passed: true }],
    });
    expect(v.passed).toBe(true);
  });
});

describe("CriteriaSchema status-class + window fields", () => {
  it("parses the 6 new fields", () => {
    const r = CriteriaSchema.safeParse({
      max_4xx_rate: 0.1,
      max_5xx_rate: 0,
      max_4xx_count: 3,
      max_5xx_count: 0,
      min_window_rps: 50,
      rps_warmup_seconds: 5,
    });
    expect(r.success).toBe(true);
  });
  it("rejects out-of-range rate", () => {
    expect(CriteriaSchema.safeParse({ max_5xx_rate: 1.5 }).success).toBe(false);
  });
  it("rejects non-integer count", () => {
    expect(CriteriaSchema.safeParse({ max_5xx_count: 1.5 }).success).toBe(false);
  });
});

describe("CriteriaSchema mean/max/percentile fields", () => {
  it("accepts the three new fields", () => {
    const r = CriteriaSchema.safeParse({
      max_mean_ms: 3000.5,
      max_max_ms: 60000,
      max_percentiles_ms: [{ percentile: 99.9, max_ms: 8000 }],
    });
    expect(r.success).toBe(true);
    if (r.success) expect(r.data.max_percentiles_ms?.[0].percentile).toBe(99.9);
  });
  it("accepts absence", () => {
    const r = CriteriaSchema.safeParse({ max_p95_ms: 100 });
    expect(r.success).toBe(true);
    if (r.success) {
      expect(r.data.max_mean_ms).toBeUndefined();
      expect(r.data.max_percentiles_ms).toBeUndefined();
    }
  });
});

describe("step_criteria wire (step-level SLO)", () => {
  it("CriteriaSchema parses step_criteria array", () => {
    const r = CriteriaSchema.safeParse({
      step_criteria: [
        { metric: "p95_ms", op: "max", threshold: 300, target: "stepA" },
        { metric: "5xx_rate", op: "max", threshold: 0.02, target: "stepB" },
      ],
    });
    expect(r.success).toBe(true);
    if (r.success) {
      expect(r.data.step_criteria?.[0].target).toBe("stepA");
      expect(r.data.step_criteria?.[1].op).toBe("max");
    }
  });
  it("treats absent step_criteria as undefined", () => {
    const r = CriteriaSchema.safeParse({ max_p95_ms: 100 });
    expect(r.success && r.data.step_criteria).toBeUndefined();
  });
  it("CriterionResultSchema carries an optional target (step name)", () => {
    const withTarget = VerdictSchema.parse({
      passed: false,
      criteria: [
        {
          metric: "p95_ms",
          direction: "max",
          threshold: 300,
          actual: 420,
          passed: false,
          target: "stepA",
        },
      ],
    });
    expect(withTarget.criteria[0].target).toBe("stepA");
    // run-level rows omit target → absent
    const noTarget = VerdictSchema.parse({
      passed: true,
      criteria: [{ metric: "rps", direction: "min", threshold: 100, actual: 200, passed: true }],
    });
    expect(noTarget.criteria[0].target).toBeUndefined();
  });
});

describe("ReportSummarySchema.mean_ms", () => {
  // R3: ReportSummarySchema must accept mean_ms (server always emits it, non-optional).
  // Schema is .strict() so adding the field is mandatory for existing parsing to keep working.
  it("parses a summary fixture containing mean_ms", () => {
    const result = ReportSummarySchema.safeParse({
      count: 100,
      errors: 2,
      rps: 50.0,
      duration_seconds: 2,
      mean_ms: 25,
      p50_ms: 20,
      p95_ms: 80,
      p99_ms: 120,
    });
    expect(result.success).toBe(true);
    if (result.success) {
      expect(result.data.mean_ms).toBe(25);
    }
  });

  it("rejects a negative mean_ms (nonnegative constraint)", () => {
    const result = ReportSummarySchema.safeParse({
      count: 0,
      errors: 0,
      rps: 0,
      duration_seconds: 1,
      mean_ms: -1,
      p50_ms: 0,
      p95_ms: 0,
      p99_ms: 0,
    });
    expect(result.success).toBe(false);
  });

  it("rejects a summary missing mean_ms (strict schema)", () => {
    const result = ReportSummarySchema.safeParse({
      count: 0,
      errors: 0,
      rps: 0,
      duration_seconds: 1,
      p50_ms: 0,
      p95_ms: 0,
      p99_ms: 0,
    });
    expect(result.success).toBe(false);
  });
});

describe("InsightSchema achieved/target_per_sec (ADR-0046 R5)", () => {
  const base = { kind: "load_gen_saturated", severity: "warning" as const };

  it("parses achieved_per_sec/target_per_sec when present", () => {
    const parsed = InsightSchema.parse({
      ...base,
      achieved_per_sec: 2.5,
      target_per_sec: 20.0,
    });
    expect(parsed.achieved_per_sec).toBe(2.5);
    expect(parsed.target_per_sec).toBe(20.0);
  });

  it("treats absent achieved_per_sec/target_per_sec as undefined (server omits None)", () => {
    const parsed = InsightSchema.parse(base);
    expect(parsed.achieved_per_sec).toBeUndefined();
    expect(parsed.target_per_sec).toBeUndefined();
  });

  it("keeps attempted_per_sec/sent_ratio", () => {
    const parsed = InsightSchema.parse({ ...base, attempted_per_sec: 287.25, sent_ratio: 0.75 });
    expect(parsed.attempted_per_sec).toBe(287.25);
    expect(parsed.sent_ratio).toBe(0.75);
  });
});

describe("verdict wire", () => {
  const baseRun = {
    id: "r1",
    scenario_id: "s1",
    scenario_yaml: "version: 1\nname: t\nsteps: []\n",
    status: "completed" as const,
    profile: { vus: 1, duration_seconds: 1 },
    env: {},
    started_at: null,
    ended_at: null,
    created_at: 1,
  };
  const verdict = {
    passed: false,
    criteria: [
      { metric: "p95_ms", direction: "max" as const, threshold: 300, actual: 420, passed: false },
    ],
  };

  it("RunSchema accepts a verdict object", () => {
    expect(RunSchema.parse({ ...baseRun, verdict }).verdict?.passed).toBe(false);
  });
  it("RunSchema accepts verdict null (server None)", () => {
    expect(RunSchema.parse({ ...baseRun, verdict: null }).verdict).toBeNull();
  });
  it("RunSchema accepts absent verdict (backward compat)", () => {
    expect(RunSchema.parse(baseRun).verdict).toBeUndefined();
  });
  it("ScheduleEventSchema accepts verdict + null", () => {
    const ev = { id: "e1", at: 1, kind: "fired", run_id: "r1" };
    expect(ScheduleEventSchema.parse({ ...ev, verdict }).verdict?.passed).toBe(false);
    expect(ScheduleEventSchema.parse({ ...ev, verdict: null }).verdict).toBeNull();
  });
});

describe("ReportSchema.validity / narrative (A11)", () => {
  const base = {
    run: {
      id: "r1",
      scenario_id: "s1",
      status: "completed",
      profile: {},
      env: {},
      started_at: 100,
      ended_at: 102,
      created_at: 99,
    },
    scenario_yaml: "version: 1\nname: x\nsteps: []\n",
    summary: {
      count: 10,
      errors: 1,
      rps: 5,
      duration_seconds: 2,
      mean_ms: 30,
      p50_ms: 10,
      p95_ms: 50,
      p99_ms: 90,
    },
    windows: [],
    steps: [],
    status_distribution: { "200": 9, "0": 1 },
    dropped: 0,
  };

  const validity = {
    level: "suspect" as const,
    reasons: [
      {
        kind: "transport_heavy",
        severity: "critical" as const,
        pct: 0.8,
        count: 80,
      },
    ],
  };

  const narrative = {
    can_claim: ["client_reachability_issue"],
    cannot_claim: ["sut_capacity", "slo_as_capacity", "production_identity"],
  };

  it("parses a report carrying validity and narrative", () => {
    const parsed = ReportSchema.parse({ ...base, validity, narrative });
    expect(parsed.validity?.level).toBe("suspect");
    expect(parsed.validity?.reasons[0].kind).toBe("transport_heavy");
    expect(parsed.validity?.reasons[0].pct).toBe(0.8);
    expect(parsed.validity?.reasons[0].count).toBe(80);
    expect(parsed.narrative?.can_claim).toEqual(["client_reachability_issue"]);
    expect(parsed.narrative?.cannot_claim).toContain("production_identity");
  });

  it("treats absent validity/narrative as undefined (old servers omit)", () => {
    const parsed = ReportSchema.parse(base);
    expect(parsed.validity).toBeUndefined();
    expect(parsed.narrative).toBeUndefined();
  });

  it("rejects unknown severity on ValidityReason", () => {
    expect(
      ValidityReasonSchema.safeParse({
        kind: "zero_requests",
        severity: "fatal",
      }).success,
    ).toBe(false);
  });

  it("rejects unknown validity.level", () => {
    expect(ValiditySchema.safeParse({ level: "good", reasons: [] }).success).toBe(false);
  });

  it("ValiditySchema / NarrativeSchema parse standalone", () => {
    expect(ValiditySchema.parse({ level: "ok", reasons: [] }).level).toBe("ok");
    expect(NarrativeSchema.parse({ can_claim: [], cannot_claim: [] }).can_claim).toEqual([]);
  });

  it("ReportSchema.strict rejects unknown top-level keys", () => {
    expect(() => ReportSchema.parse({ ...base, validity, extra_field: 1 })).toThrow();
  });

  it("rejects negative reason count", () => {
    expect(
      ValidityReasonSchema.safeParse({
        kind: "transport_heavy",
        severity: "warning",
        count: -1,
      }).success,
    ).toBe(false);
  });
});

describe("ReportStepSchema.loop_split", () => {
  const st = { count: 1, error_count: 0, p50_ms: 1, p95_ms: 2, p99_ms: 3 };
  const step = {
    step_id: "a",
    count: 2,
    error_count: 0,
    status_counts: { "200": 2 },
    p50_ms: 1,
    p95_ms: 2,
    p99_ms: 3,
  };
  it("loop_split 없는 스텝과 있는 스텝 모두 통과", () => {
    expect(ReportStepSchema.safeParse(step).success).toBe(true);
    const r = ReportStepSchema.safeParse({ ...step, loop_split: { final: st, retry: st } });
    expect(r.success).toBe(true);
  });
  it("final에 모르는 키는 실패", () => {
    const r = ReportStepSchema.safeParse({
      ...step,
      loop_split: { final: { ...st, extra: 1 }, retry: st },
    });
    expect(r.success).toBe(false);
  });
  it("loop_split: null은 실패(서버는 키를 생략한다)", () => {
    expect(ReportStepSchema.safeParse({ ...step, loop_split: null }).success).toBe(false);
  });
});

describe("steady·basis 스키마", () => {
  const report = {
    run: {
      id: "R1",
      scenario_id: "S1",
      status: "completed",
      profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 2 },
      env: {},
      started_at: 100,
      ended_at: 102,
      created_at: 99,
    },
    scenario_yaml: "version: 1\nname: x\nsteps: []\n",
    summary: {
      count: 10,
      errors: 1,
      rps: 5.0,
      duration_seconds: 2,
      mean_ms: 30,
      p50_ms: 10,
      p95_ms: 50,
      p99_ms: 90,
    },
    windows: [],
    steps: [],
    status_distribution: { "200": 9, "500": 1 },
    dropped: 0,
  };
  // 서버가 실제로 직렬화한 모양(controller report_test)
  const measured = {
    config: { discard_seconds: 5, hold_seconds: 30, ramp_seconds: 10 },
    default: "steady",
    dropped_whole_run: false,
    other: {
      count: 280,
      duration_seconds: 40,
      error_rate: 0.05357142857142857,
      p50_ms: 20,
      p95_ms: 500,
      p99_ms: 500,
      rps: 7.0,
    },
    selected: "steady",
    state: "measured",
    t0_estimated: false,
    window: { end_ms: 1700000040000, measured_seconds: 25, start_ms: 1700000015000 },
  };
  const notReached = {
    config: { discard_seconds: 5, hold_seconds: 30, ramp_seconds: 10 },
    default: "whole",
    dropped_whole_run: false,
    other: null,
    selected: "whole",
    state: "not_reached",
    t0_estimated: false,
    window: null,
  };

  it("basis 블록(값 찬 것·window/other null)을 통과시킨다", () => {
    expect(ReportSchema.parse({ ...report, basis: measured }).basis?.window?.measured_seconds).toBe(
      25,
    );
    const r = ReportSchema.parse({ ...report, basis: notReached });
    expect(r.basis?.window).toBeNull();
    expect(r.basis?.other).toBeNull();
  });

  it("basis가 없는 리포트도 통과한다", () => {
    expect(ReportSchema.parse(report).basis).toBeUndefined();
  });

  it("알 수 없는 state·basis 키는 거부한다", () => {
    expect(ReportSchema.safeParse({ ...report, basis: { ...measured, state: "x" } }).success).toBe(
      false,
    );
    expect(ReportSchema.safeParse({ ...report, basis: { ...measured, extra: 1 } }).success).toBe(
      false,
    );
  });

  it("ProfileSchema가 steady를 버리지 않고 target은 없어도 된다", () => {
    const steady = { ramp_seconds: 20, hold_seconds: 40, discard_seconds: 5, target: 40 };
    expect(ProfileSchema.parse({ vus: 0, duration_seconds: 0, steady }).steady).toEqual(steady);
    const noTarget = { ramp_seconds: 0, hold_seconds: 60, discard_seconds: 5 };
    expect(ProfileSchema.parse({ vus: 0, duration_seconds: 60, steady: noTarget }).steady).toEqual(
      noTarget,
    );
    expect(ProfileSchema.parse({ vus: 1, duration_seconds: 1 }).steady).toBeUndefined();
  });
});

describe("LatencyStatsSchema (stats 블록)", () => {
  const stats = {
    min_us: 900,
    mean_us: 1500,
    max_us: 90000,
    stdev_us: 300,
    p50_us: 1000,
    p90_us: 2000,
    p95_us: 3000,
    p99_us: 80000,
    capped: false,
  };
  const summary = {
    count: 10,
    errors: 0,
    rps: 1,
    duration_seconds: 10,
    mean_ms: 1,
    p50_ms: 1,
    p95_ms: 3,
    p99_ms: 80,
  };
  const step = {
    step_id: "s",
    count: 1,
    error_count: 0,
    status_counts: { "200": 1 },
    p50_ms: 1,
    p95_ms: 1,
    p99_ms: 1,
  };
  const worker = { worker_id: "w", count: 1, errors: 0, p50_ms: 1, p95_ms: 1, p99_ms: 1 };
  const other = {
    rps: 1,
    p50_ms: 1,
    p95_ms: 1,
    p99_ms: 1,
    error_rate: 0,
    count: 1,
    duration_seconds: 1,
  };
  const basis = {
    selected: "whole",
    default: "whole",
    state: "measured",
    config: { ramp_seconds: 0, hold_seconds: 10, discard_seconds: 0 },
    window: null,
    t0_estimated: false,
    dropped_whole_run: false,
    other: null,
  };

  it("accepts stats present or absent on all four holders", () => {
    expect(ReportSummarySchema.safeParse(summary).success).toBe(true);
    expect(ReportSummarySchema.safeParse({ ...summary, stats }).success).toBe(true);
    expect(ReportStepSchema.safeParse({ ...step, stats }).success).toBe(true);
    expect(WorkerBreakdownSchema.safeParse(worker).success).toBe(true);
    expect(WorkerBreakdownSchema.safeParse({ ...worker, stats }).success).toBe(true);
    const b = ReportBasisSchema.safeParse({ ...basis, other: { ...other, stats } });
    expect(b.success).toBe(true);
  });

  it("rejects an unknown key inside stats (.strict())", () => {
    expect(LatencyStatsSchema.safeParse({ ...stats, p999_us: 1 }).success).toBe(false);
    expect(ReportSummarySchema.safeParse({ ...summary, stats: { ...stats, x: 1 } }).success).toBe(
      false,
    );
  });
});

describe("ReportWindowSchema n·mean_us·capped / latency_by_second (verdict-stats 4a)", () => {
  const win = {
    ts_second: 100,
    step_id: "stepA",
    count: 5,
    error_count: 0,
    status_counts: { "200": 5 },
    p50_ms: 10,
    p95_ms: 20,
    p99_ms: 30,
    n: 5,
  };
  const report = (over: Record<string, unknown>) => ({
    run: {
      id: "R1",
      scenario_id: "S1",
      status: "completed",
      profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 2 },
      env: {},
      started_at: 100,
      ended_at: 102,
      created_at: 99,
    },
    scenario_yaml: "version: 1\nname: x\nsteps: []\n",
    summary: {
      count: 10,
      errors: 1,
      rps: 5.0,
      duration_seconds: 2,
      mean_ms: 30,
      p50_ms: 10,
      p95_ms: 50,
      p99_ms: 90,
    },
    windows: [win],
    steps: [],
    status_distribution: { "200": 9 },
    dropped: 0,
    ...over,
  });

  it("n is required (no default)", () => {
    const noN: Record<string, unknown> = { ...win };
    delete noN.n;
    expect(ReportWindowSchema.safeParse(noN).success).toBe(false);
    expect(ReportWindowSchema.safeParse(win).success).toBe(true);
  });

  it("accepts mean_us and capped", () => {
    expect(
      ReportWindowSchema.safeParse({ ...win, n: 3, mean_us: 2000, capped: true }).success,
    ).toBe(true);
  });

  it("SecondLatencySchema is strict and tolerates absent optionals", () => {
    expect(SecondLatencySchema.safeParse({ ts_second: 1, n: 0, foo: 1 }).success).toBe(false);
    expect(SecondLatencySchema.safeParse({ ts_second: 1, n: 0 }).success).toBe(true);
  });

  it("ReportSchema passes without latency_by_second", () => {
    expect(ReportSchema.safeParse(report({})).success).toBe(true);
  });

  it("ReportSchema passes with capped window and capped second", () => {
    const r = report({
      windows: [{ ...win, n: 4, mean_us: 30007796, capped: true }],
      latency_by_second: [
        { ts_second: 2, n: 4, mean_us: 30007796, p95_us: 60000000, capped: true },
      ],
    });
    expect(ReportSchema.safeParse(r).success).toBe(true);
  });
});
