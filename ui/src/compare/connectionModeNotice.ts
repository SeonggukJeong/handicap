import { comparedConnections, type ConnectionName } from "../api/connectionMode";
import type { Report } from "../api/schemas";
import { ko } from "../i18n/ko";

export interface ConnectionModeNoticeRun {
  id: string;
  name: ConnectionName;
  baseline: boolean;
}

/** 비교하는 run의 연결 방식이 서로 다를 때만 안내를 만든다. `lead`는 굵은 부분,
 * `many`는 비교하는 run이 셋 이상(읽지 못해 목록에서 빠진 run도 센다). */
export function connectionModeNotice(
  reports: Array<Pick<Report, "run" | "connections">>,
  baselineId: string,
): { many: boolean; lead: string; rest: string; runs: ConnectionModeNoticeRun[] } | null {
  const names = comparedConnections(reports);
  if (!names) return null;
  const baseIdx = Math.max(
    0,
    reports.findIndex((r) => r.run.id === baselineId),
  );
  const runs = reports.flatMap((r, i) => {
    const name = names[i];
    return name === null ? [] : [{ id: r.run.id, name, baseline: i === baseIdx }];
  });
  if (runs.every((r) => r.name === runs[0].name)) return null;

  const t = ko.compare;
  const many = reports.length >= 3;
  if (many) {
    return { many, lead: t.connectionModeManyLead, rest: t.connectionModeTail, runs };
  }
  const label = ko.connectionMode.name;
  const [base, other] = runs[0].baseline ? runs : [runs[1], runs[0]];
  const pair = t.connectionModePairRuns(label[base.name], label[other.name]);
  return { many, lead: t.connectionModePairLead, rest: `${pair} ${t.connectionModeTail}`, runs };
}
