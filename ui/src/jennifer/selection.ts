import { JenniferRunConfigSchema, type JenniferRunConfig } from "../api/schemas";
import type { Baseline } from "../api/jennifer";
import { ko } from "../i18n/ko";

export type JenniferSelection =
  | { mode: "none" }
  | { mode: "all" }
  | { mode: "selected"; domainIds: number[] };

const REMEMBER_KEY = "handicap:run:jennifer-selection:v1";

export function selectionToConfig(
  sel: JenniferSelection,
  connectionId: number,
): JenniferRunConfig | undefined {
  if (sel.mode === "none") return undefined;
  if (sel.mode === "all") return { targets: [{ connection_id: connectionId, mode: "all" }] };
  return {
    targets: [{ connection_id: connectionId, mode: "selected", domain_ids: sel.domainIds }],
  };
}

export function selectionFromConfig(
  cfg: JenniferRunConfig | undefined,
  connectionId: number | undefined,
): { kind: "selection"; selection: JenniferSelection } | { kind: "orphan" } {
  if (cfg === undefined) return { kind: "selection", selection: { mode: "none" } };
  if (connectionId === undefined || cfg.targets.length !== 1) return { kind: "orphan" };
  const t = cfg.targets[0];
  if (t.connection_id !== connectionId) return { kind: "orphan" };
  if (t.mode === "all") return { kind: "selection", selection: { mode: "all" } };
  return { kind: "selection", selection: { mode: "selected", domainIds: t.domain_ids ?? [] } };
}

export function selectionHint(sel: JenniferSelection): string | undefined {
  if (sel.mode === "none") return undefined;
  if (sel.mode === "all") return ko.jennifer.hintAll;
  return ko.jennifer.hintSelected(sel.domainIds.length);
}

function fmt(n: number | undefined): string {
  return n === undefined ? "–" : n.toLocaleString("en-US");
}

export type SummaryPart = { label: string; value: string };

export function baselineSummaryParts(b: Baseline | undefined): SummaryPart[] | null {
  if (!b) return null;
  const parts: SummaryPart[] = [];
  if (b.mem_request_mb !== undefined || b.mem_limit_mb !== undefined) {
    parts.push({
      label: ko.jennifer.summaryMemLabel,
      value: ko.jennifer.summaryMemValue(fmt(b.mem_request_mb), fmt(b.mem_limit_mb)),
    });
  }
  if (b.cpu_request_m !== undefined || b.cpu_limit_m !== undefined) {
    parts.push({
      label: ko.jennifer.summaryCpuLabel,
      value: ko.jennifer.summaryCpuValue(fmt(b.cpu_request_m), fmt(b.cpu_limit_m)),
    });
  }
  return parts.length === 0 ? null : parts;
}

export function baselineSummary(b: Baseline | undefined): string | null {
  const parts = baselineSummaryParts(b);
  if (parts === null) return null;
  return `${parts.map((p) => `${p.label} ${p.value}`).join(" · ")} ${ko.jennifer.summarySuffix}`;
}

export function configHint(cfg: JenniferRunConfig): string | undefined {
  if (cfg.targets.length !== 1) return undefined;
  const t = cfg.targets[0];
  return t.mode === "all"
    ? ko.jennifer.hintAll
    : ko.jennifer.hintSelected(t.domain_ids?.length ?? 0);
}

export function readRememberedSelection(): JenniferRunConfig | "none" | null {
  try {
    const raw = window.localStorage.getItem(REMEMBER_KEY);
    if (raw === null) return null;
    const parsed: unknown = JSON.parse(raw);
    if (parsed === "none") return "none";
    const r = JenniferRunConfigSchema.safeParse(parsed);
    return r.success ? r.data : null;
  } catch {
    return null;
  }
}

export function writeRememberedSelection(v: JenniferRunConfig | "none"): void {
  try {
    window.localStorage.setItem(REMEMBER_KEY, JSON.stringify(v));
  } catch {
    // 저장은 편의 기능이라 실패해도 무시한다
  }
}
