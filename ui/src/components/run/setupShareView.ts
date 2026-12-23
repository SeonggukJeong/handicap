import type { DataBinding, SetupShare } from "../../api/schemas";
import type { Scenario } from "../../scenario/model";
import { setupSteps } from "../../scenario/model";
import { buildVarRefIndex } from "../../scenario/scanVars";
import { setupRequestTexts, setupUsedVars } from "../../scenario/setupUsedVars";

export type SetupUnit = "slot" | "vu";

export interface SetupShareInput {
  scenario: Scenario;
  loadModel: "open" | "closed";
  rateMode: "fixed" | "curve" | "stair" | "mix";
  vus: number | null;
  vuPeak: number | null;
  maxInFlight: number | null; // loadFieldsForNotices 결과
  bindings: ReadonlyArray<DataBinding>;
  datasets: ReadonlyArray<{ id: string; name: string; row_count: number }> | null; // null = 읽는 중
  simpleMode: boolean;
  poolMode: boolean;
  selected: SetupShare | null;
}

export type PerRowState =
  | { kind: "hidden" } // 준비가 쓰는 변수 없음, 안 골랐음
  | { kind: "no_vars" } // 변수 없음인데 골라져 있음
  | { kind: "simple" } // 간단 모드 + 준비 바인딩 없음
  | { kind: "unconnected"; vars: string[] } // 준비 바인딩 없음
  | {
      kind: "ready";
      varying: string[];
      fixed: string[];
      count: number | null;
      rows: number | null;
      truncated: boolean;
    };

export interface SetupShareView {
  unit: SetupUnit;
  usedVars: string[];
  perUnit: { count: number | null; max: boolean };
  perRow: PerRowState;
  bindingNotes: { datasetName: string; extraColumns: boolean }[]; // 고른 것이 once·per_row일 때만
  poolNote: boolean; // poolMode && 고른 것이 once·per_row
  sameValuesHint: boolean;
  blocked: boolean; // 고른 것이 per_row && perRow.kind !== "ready"
  selectedCount: { count: number | null; max: boolean }; // 부하 모델 줄용
}

const VU_ID_TOKEN = /\$\{\s*vu_id\s*(:[^}]*)?\}/;

export function setupShareView(i: SetupShareInput): SetupShareView {
  const open = i.loadModel === "open";
  const unit: SetupUnit = open ? "slot" : "vu";
  const units = open ? i.maxInFlight : i.rateMode === "curve" ? i.vuPeak : i.vus;
  const perUnit = { count: units, max: open || i.rateMode === "curve" };

  const usedVars = setupUsedVars(i.scenario);
  const used = new Set(usedVars);

  // 준비 바인딩 = 준비가 쓰는 변수에 열을 연결한 바인딩
  const setupBindings = i.bindings.filter((b) =>
    b.mappings.some((m) => m.kind === "column" && used.has(m.var)),
  );
  const varyingSet = new Set<string>();
  for (const b of setupBindings)
    for (const m of b.mappings) if (m.kind === "column" && used.has(m.var)) varyingSet.add(m.var);
  const varying = usedVars.filter((v) => varyingSet.has(v));
  const fixed = usedVars.filter((v) => !varyingSet.has(v));

  let perRow: PerRowState;
  if (usedVars.length === 0)
    perRow = i.selected === "per_row" ? { kind: "no_vars" } : { kind: "hidden" };
  else if (setupBindings.length > 0) {
    // 하나라도 목록에 없으면 모른다(아는 것만의 최댓값은 모르는 쪽보다 작을 수 있다)
    let rows: number | null = null;
    if (i.datasets !== null) {
      const byId = new Map(i.datasets.map((d) => [d.id, d.row_count]));
      const counts = setupBindings.map((b) => byId.get(b.dataset_id));
      if (counts.every((c): c is number => c !== undefined)) rows = Math.max(...counts);
    }
    const count = rows !== null && units !== null ? Math.min(rows, units) : null;
    const truncated = rows !== null && units !== null && rows > units;
    perRow = { kind: "ready", varying, fixed, count, rows, truncated };
  } else if (i.simpleMode) perRow = { kind: "simple" };
  else perRow = { kind: "unconnected", vars: usedVars };

  const shared = i.selected === "once" || i.selected === "per_row";
  const bindingNotes = shared
    ? setupBindings.map((b) => ({
        datasetName: i.datasets?.find((d) => d.id === b.dataset_id)?.name ?? b.dataset_id,
        extraColumns: b.mappings.some((m) => m.kind === "column" && !used.has(m.var)),
      }))
    : [];

  const hasGenerator = usedVars.some((n) => {
    const v = i.scenario.variables[n];
    return v !== undefined && typeof v !== "string";
  });
  const usesVuId = setupSteps(i.scenario).some((s) => {
    const { plain, jsonLeaves } = setupRequestTexts(s);
    return [...plain, ...jsonLeaves].some((t) => VU_ID_TOKEN.test(t));
  });
  const sameValuesHint =
    i.selected === null &&
    setupBindings.length === 0 &&
    !hasGenerator &&
    !usesVuId &&
    units !== null &&
    units > 1;

  const selectedCount =
    i.selected === null
      ? perUnit
      : i.selected === "once"
        ? { count: 1, max: false }
        : { count: perRow.kind === "ready" ? perRow.count : null, max: false };

  return {
    unit,
    usedVars,
    perUnit,
    perRow,
    bindingNotes,
    poolNote: i.poolMode && shared,
    sameValuesHint,
    blocked: i.selected === "per_row" && perRow.kind !== "ready",
    selectedCount,
  };
}

export type AutoSetupShare = { share: "once" } | { share: "per_row"; rows: number; units: number };

/**
 * 사용자가 아직 고르지 않은 새 설정에서 미리 골라 둘 방식. null = 슬롯·VU마다 한 번씩.
 * 같은 값으로 준비를 되풀이하는 것이 확실할 때만 줄인다 — 행 수나 슬롯 수를 모르면 null.
 */
export function autoSetupShare(i: Omit<SetupShareInput, "selected">): AutoSetupShare | null {
  // 본 스텝이 없으면 준비 요청이 곧 이 run이 보내는 전부라 줄이지 않는다
  if (setupSteps(i.scenario).length === 0 || i.scenario.steps.length === 0) return null;
  const v = setupShareView({ ...i, selected: null });
  if (v.sameValuesHint) return { share: "once" };
  const rows = v.perRow.kind === "ready" ? v.perRow.rows : null;
  const units = v.perUnit.count;
  if (rows === null || rows < 1 || units === null || rows >= units) return null;
  return perRowChangesMainData(i.scenario, i.bindings, v.usedVars)
    ? null
    : { share: "per_row", rows, units };
}

/**
 * `per_row`는 준비 바인딩의 행을 슬롯·VU마다 끝까지 고정한다. 반복마다 행을 바꾸던 값을 본 스텝도
 * 쓰고 있으면 보내는 데이터가 달라지고, `unique`는 행을 다 쓰면 멈추던 동작이 사라진다.
 */
function perRowChangesMainData(
  scenario: Scenario,
  bindings: ReadonlyArray<DataBinding>,
  usedVars: string[],
): boolean {
  const used = new Set(usedVars);
  const setupIds = new Set(setupSteps(scenario).map((s) => s.id));
  const refs = buildVarRefIndex(scenario);
  const inMain = (name: string) => (refs.get(name) ?? []).some((id) => !setupIds.has(id));
  return bindings.some((b) => {
    const columns = b.mappings.filter((m) => m.kind === "column").map((m) => m.var);
    if (b.policy === "per_vu" || !columns.some((c) => used.has(c))) return false;
    return b.policy === "unique" || columns.some(inMain);
  });
}
