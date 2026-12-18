import { deriveLoadMode } from "../components/run/loadModel";
import { ProfileSchema, type Report } from "../api/schemas";
import { ko } from "../i18n/ko";

/** run의 준비 스텝 실행 방식 이름. 첫 줄 이름은 그 run의 단위(열린 부하 = 슬롯, 닫힌 부하 = VU)를 따른다. */
export function setupShareName(profile: unknown): string | null {
  const p = ProfileSchema.safeParse(profile);
  if (!p.success) return null;
  const t = ko.runDialog.setupShare;
  if (p.data.setup_share === "once") return t.onceTitle;
  if (p.data.setup_share === "per_row") return t.perRowTitle;
  return t.perUnitTitle(deriveLoadMode(p.data).loadModel === "open" ? "slot" : "vu");
}

/** 방식의 열쇠(이름 아님): 키 없음은 단위와 상관없이 하나다. */
function setupShareKey(profile: unknown): string | null {
  const p = ProfileSchema.safeParse(profile);
  return p.success ? (p.data.setup_share ?? "per_unit") : null;
}

/**
 * 준비 스텝이 있는 run끼리 실행 방식이 다를 때만 안내를 만든다. 「준비 성공·실패」는 방식에 따라
 * 슬롯·VU 수이거나 실행 횟수라 그대로 비교할 수 없다.
 */
export function setupShareNotice(
  reports: Array<Pick<Report, "run" | "setup">>,
  baselineId: string,
): { text: string } | null {
  const named = reports
    .filter((r) => r.setup)
    .map((r) => ({
      id: r.run.id,
      key: setupShareKey(r.run.profile),
      name: setupShareName(r.run.profile),
    }))
    .filter(
      (r): r is { id: string; key: string; name: string } => r.name !== null && r.key !== null,
    );
  if (named.length < 2) return null;
  if (named.every((r) => r.key === named[0].key)) return null;
  if (named.length >= 3) return { text: ko.compare.setupShareNoticeMany };
  const base = named.find((r) => r.id === baselineId) ?? named[0];
  const other = named.find((r) => r !== base) ?? named[1];
  return { text: ko.compare.setupShareNoticePair(base.name, other.name) };
}
