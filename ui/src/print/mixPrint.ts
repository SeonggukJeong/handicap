// 인쇄 「요청별 목표와 실제」 절의 모델. 숫자와 문장은 화면과 같은 `report/mixReport`에서 온다.
import type { Report, ReportRequestMix } from "../api/schemas";
import { largest } from "../components/report/mix/mixRows";
import { ko } from "../i18n/ko";
import type { LinePart } from "../i18n/lineParts";
import {
  anyFar,
  leadParts,
  mixReasons,
  mixReportModel,
  shortLeadParts,
  slowest,
  type MixReason,
  type MixReportModel,
  type MixSegmentView,
} from "../report/mixReport";
import { fmtMs } from "./format";
import type { StepRow } from "./stepTable";

/** 그림을 싣는 요청의 수. */
export const CHARTS_SHOWN = 6;

export type MixPrintModel = {
  model: MixReportModel;
  mix: ReportRequestMix;
  lead: LinePart[];
  /** 자리가 모자란 요약본의 문장. */
  shortLead: LinePart[];
  /** 그림을 실을 요청의 줄 번호, 한 줄에 둘씩. 부하가 시작되지 않은 run은 빈 목록. */
  charts: [number, number | null][];
  /** 5% 넘게 다른 줄이 있을 때만, 아니면 빈 목록. */
  reasons: MixReason[];
};

/** 쪽을 넘어 나뉠 수 있는 블록. */
const MIX_TABLES = ["mix", "mixseg", "mixcharts", "mixwhy"] as const;
export type MixTableId = (typeof MIX_TABLES)[number];
export const isMixTable = (id: string): id is MixTableId =>
  (MIX_TABLES as readonly string[]).includes(id);

/** 응답 시간 글자. 값이 없으면 「–」. */
export const mixLatency = (us: number | null): string =>
  us === null ? ko.print.fmt.noTarget : fmtMs(us / 1000);

/**
 * 주소는 단계별 표의 가린 주소(`requestLine`)다. 가린 주소는 서로 같을 수 있고 길이에 끝이 없어,
 * 이름이 같은 요청은 단계별 표의 번호로 가른다. 요청별 목표가 없는 run은 null.
 */
export function mixPrintModel(report: Report, stepRows: StepRow[]): MixPrintModel | null {
  const steps = new Map(stepRows.map((r) => [r.stepId, r]));
  const model = mixReportModel(
    report,
    (id) => steps.get(id)?.requestLine ?? null,
    (label, id) => {
      const no = steps.get(id)?.no;
      return no === undefined ? label : ko.print.mix.numberedLabel(no, label);
    },
  );
  if (!report.request_mix || model === null) return null;
  const drawn = model.loadStarted ? largest(model.requests, CHARTS_SHOWN) : [];
  const charts: [number, number | null][] = [];
  for (let i = 0; i < drawn.length; i += 2) {
    charts.push([drawn[i].index, drawn[i + 1]?.index ?? null]);
  }
  const reasons = mixReasons(model);
  return {
    model,
    mix: report.request_mix,
    lead: leadParts(model, mixLatency),
    shortLead: shortLeadParts(model),
    charts,
    reasons: anyFar(reasons) ? reasons : [],
  };
}

/** 구간에서 가장 느린 요청과 그 p95. 통과한 요청이 없으면 「–」. */
export function slowestText(model: MixReportModel, segment: MixSegmentView): string {
  const found = slowest(segment, model.requests);
  return found === null
    ? ko.print.fmt.noTarget
    : ko.print.mix.slowestCell(found.row.label, mixLatency(found.us));
}
