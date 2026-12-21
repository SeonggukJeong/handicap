// 실패 응답 코드 보일 모델(body-check B3). 서버가 준 `failure_fields`를 화면·인쇄가 같이 쓰는 꼴로.
import type { FailureFieldsReport, ReportStep } from "../api/schemas";

export type FailureCodeRow = NonNullable<FailureFieldsReport["counts"]>["codes"][number];
export type FieldBranch = "no_body" | "not_json" | "missing" | "not_scalar";
export const BRANCH_ORDER: readonly FieldBranch[] = [
  "no_body",
  "not_json",
  "missing",
  "not_scalar",
];
export const CODES_FIRST_ROWS = 10;
export const CODES_SUMMARY_TOP = 3;
export const LONG_VALUE_CHARS = 120;
export const PRINT_CODE_CHARS = 24;

type Paths = { codePath: string; messagePath?: string; maxValues: number; maxChars: number };
export type StepCodesView =
  | (Paths & { kind: "unrecorded" })
  | (Paths & {
      kind: "counts";
      codes: FailureCodeRow[];
      branches: { branch: FieldBranch; count: number }[];
      unextracted: number;
      other: number;
    });

/** 키 없음·오류 0 → null. counts null → unrecorded. */
export function stepCodesView(
  step: Pick<ReportStep, "failure_fields" | "error_count">,
): StepCodesView | null {
  const ff = step.failure_fields;
  if (!ff || step.error_count === 0) return null;
  const paths: Paths = {
    codePath: ff.code_path,
    ...(ff.message_path !== undefined ? { messagePath: ff.message_path } : {}),
    maxValues: ff.max_values,
    maxChars: ff.max_chars,
  };
  const c = ff.counts;
  if (c === null) return { ...paths, kind: "unrecorded" };
  const branches = BRANCH_ORDER.map((branch) => ({ branch, count: c[branch] })).filter(
    (b) => b.count > 0,
  );
  return {
    ...paths,
    kind: "counts",
    codes: c.codes,
    branches,
    unextracted: branches.reduce((s, b) => s + b.count, 0),
    other: c.other,
  };
}

/** 접힌 줄·인쇄가 같이 쓰는 조각. */
export function codesSummary(
  v: Extract<StepCodesView, { kind: "counts" }>,
  top: number,
): { top: FailureCodeRow[]; more: number; unextracted: number; other: number } {
  return {
    top: v.codes.slice(0, top),
    more: Math.max(0, v.codes.length - top),
    unextracted: v.unextracted,
    other: v.other,
  };
}

const DEFAULT_IGNORABLE = /\p{Default_Ignorable_Code_Point}/u;

function hidden(cp: number): boolean {
  return (
    DEFAULT_IGNORABLE.test(String.fromCodePoint(cp)) ||
    cp <= 0x1f ||
    (cp >= 0x7f && cp <= 0x9f) ||
    cp === 0x00ad ||
    cp === 0x034f ||
    cp === 0x061c ||
    cp === 0x180e ||
    (cp >= 0x200b && cp <= 0x200f) ||
    cp === 0x2028 ||
    cp === 0x2029 ||
    (cp >= 0x202a && cp <= 0x202e) ||
    (cp >= 0x2060 && cp <= 0x2069) ||
    cp === 0xfeff ||
    (cp >= 0xfff9 && cp <= 0xfffb) ||
    (cp >= 0xe0000 && cp <= 0xe007f)
  );
}

/** 보이지 않거나 방향을 바꾸는 글자를 `[U+XXXX]`로. */
export function visibleText(s: string): string {
  let out = "";
  for (const ch of s) {
    const cp = ch.codePointAt(0) as number;
    out += hidden(cp) ? `[U+${cp.toString(16).toUpperCase().padStart(4, "0")}]` : ch;
  }
  return out;
}

export function cpLength(s: string): number {
  return Array.from(s).length;
}

export function isLongValue(shown: string): boolean {
  return cpLength(shown) > LONG_VALUE_CHARS;
}

export function clipPrintValue(shown: string): string {
  const cps = Array.from(shown);
  return cps.length <= PRINT_CODE_CHARS ? shown : cps.slice(0, PRINT_CODE_CHARS).join("") + "…";
}
