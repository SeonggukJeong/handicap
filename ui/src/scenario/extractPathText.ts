import { ko } from "../i18n/ko";
import type { PathVerdict } from "./extractPath";

export type PathField = "path" | "claim";

/** 문제 목록에 쓰는 까닭(결과·힌트·마침표 없음). 되는 경로면 null. */
export function pathReason(field: PathField, v: PathVerdict): string | null {
  const what = ko.editor.extractPathWhat[field];
  switch (v.kind) {
    case "ok":
      return null;
    case "refused":
      return ko.editor.extractPathRefused[v.why](what);
    case "unreadable":
      return ko.editor.extractPathUnreadable(what);
  }
}

/** 칸 아래 글: 까닭 + 힌트 + 결과. 보이지 않을 칸은 null로 넘긴다. */
export function pathWarnings(o: {
  path: PathVerdict | null;
  claim: PathVerdict | null;
  hasDefault: boolean;
  inSetup: boolean;
}): { path: string | null; claim: string | null } {
  const { extractPathHint: hint, extractPathResult: result } = ko.editor;
  const refused = o.path?.kind === "refused" || o.claim?.kind === "refused";
  const text = (field: PathField): string | null => {
    const v = o[field];
    const reason = v && pathReason(field, v);
    if (!v || !reason) return null;
    const parts = [`${reason}.`];
    if (v.kind === "unreadable") parts.push(hint[v.hint]);
    if (v.kind === "refused") {
      parts.push(o.hasDefault ? result.refusedDefault : result.refused);
    } else if (!refused) {
      // 준비 스텝은 기본값을 쓰지 않는다.
      parts.push(o.hasDefault && !o.inSetup ? result.unreadableDefault : result.unreadable);
    }
    return parts.join(" ");
  };
  return { path: text("path"), claim: text("claim") };
}
