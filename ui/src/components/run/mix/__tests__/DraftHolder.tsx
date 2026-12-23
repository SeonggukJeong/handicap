import { useState, type ReactNode } from "react";
import type { RequestMix } from "../../../../api/schemas";
import { draftFromMix, type MixDraft } from "../mixDraft";
import type { MixTable } from "../mixTable";
import type { MixForm } from "../useMixForm";
import { formOf, RACE_TABLE } from "./mixEditorFixtures";

/** 초안을 들고 있는 부모 — 편집이 진짜로 반영된다. */
export function Holder({
  mix,
  draft,
  table = RACE_TABLE,
  extra,
  onDraft,
  children,
}: {
  mix?: RequestMix;
  draft?: MixDraft;
  table?: MixTable;
  extra?: Partial<MixForm>;
  onDraft?: (d: MixDraft) => void;
  children: (form: MixForm) => ReactNode;
}) {
  const [now, setNow] = useState(() => draft ?? draftFromMix(mix!));
  onDraft?.(now);
  return <>{children(formOf(now, table, setNow, extra))}</>;
}
