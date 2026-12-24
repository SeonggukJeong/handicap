// 리포트의 「요청별 목표와 실제」 절. 흐름만 나눈 run에는 흐름별 시작 횟수 한 줄만 보인다.
import { Fragment, useMemo, useState } from "react";
import type { Report, ReportFlowStart, ReportRequestMix } from "../../../api/schemas";
import { ko } from "../../../i18n/ko";
import {
  difference,
  leadParts,
  mixReportModel,
  type MixReportModel,
} from "../../../report/mixReport";
import { sampleView, type SampleView } from "../../../report/sampleView";
import type { Scenario } from "../../../scenario/model";
import { MIX_COLORS, MIX_OTHER_COLOR, shownRows } from "../../run/mix/mixPlan";
import { mixTable } from "../../run/mix/mixTable";
import { PageSection } from "../../ui/PageSection";
import { SampleTag } from "../SampleTag";
import { MixFlowStarts } from "./MixFlowStarts";
import { MixReasons } from "./MixReasons";
import { MixResultTable } from "./MixResultTable";
import { latencyText } from "./mixText";

const T = ko.mixReport;

/** 문장 안에서 숫자와 단위가 다른 줄로 갈라지지 않게 한다. */
const unbroken = (us: number): string => latencyText(us).replaceAll(" ", "\u00a0");

/** 처음 고를 요청: 오류가 가장 많은 것, 오류가 없으면 목표와 가장 다른 것(같으면 앞). */
function firstRow({ requests }: MixReportModel): number | null {
  const weigh = requests.some((r) => (r.errors ?? 0) > 0)
    ? (r: (typeof requests)[number]) => r.errors ?? 0
    : (r: (typeof requests)[number]) => Math.abs(difference(r));
  let first: number | null = null;
  let most = -1;
  for (const r of requests) {
    if (weigh(r) > most) {
      first = r.index;
      most = weigh(r);
    }
  }
  return first;
}

/** 조건에 따라 나가는 횟수가 달라 어느 줄에도 없는 요청의 이름. */
function uncountedNames(mix: ReportRequestMix | undefined, scenario: Scenario | null): string[] {
  if (mix === undefined || scenario === null) return [];
  const listed = new Set(
    mix.rows.flatMap(({ row }) => ("steps" in row ? row.steps.map((s) => s.id) : [])),
  );
  return mixTable(scenario)
    .steps.filter((s) => (s.uncounted === "if" || s.uncounted === "while") && !listed.has(s.id))
    .map((s) => s.name);
}

export function MixReportSection({
  report,
  stepMeta,
  scenario,
}: {
  report: Report;
  stepMeta: Map<string, { id: string; name: string; method: string; url: string }>;
  scenario: Scenario | null; // 목표 없는 요청의 이름을 찾는 데만. 읽지 못하면 null
}) {
  const model = useMemo(
    () =>
      mixReportModel(report, (id) => {
        const step = stepMeta.get(id);
        return step === undefined ? null : `${step.method} ${step.url}`;
      }),
    [report, stepMeta],
  );
  const uncounted = useMemo(
    () => uncountedNames(report.request_mix, scenario),
    [report.request_mix, scenario],
  );
  const starts = report.flow_starts ?? [];
  if (model !== null) {
    return (
      <TargetsAndActual
        model={model}
        uncounted={uncounted}
        view={sampleView(report)}
        starts={starts}
      />
    );
  }
  if (starts.length === 0) return null;
  return (
    <div className="mb-6">
      <MixFlowStarts starts={starts} />
    </div>
  );
}

function TargetsAndActual({
  model,
  uncounted,
  view,
  starts,
}: {
  model: MixReportModel;
  uncounted: string[];
  view: SampleView;
  starts: ReportFlowStart[];
}) {
  const [selected, setSelected] = useState(() => firstRow(model));
  const colored = useMemo(
    () =>
      shownRows(
        model.requests.map((r) => r.index),
        model.rows.map((r) => r.target),
      ),
    [model],
  );
  const colorOf = (row: number): string => {
    const at = colored.indexOf(row);
    return at < 0 ? MIX_OTHER_COLOR : MIX_COLORS[at];
  };
  return (
    <PageSection
      ariaLabel={T.title}
      title={T.title}
      titleAside={view.tag && <SampleTag name={view.tag} />}
    >
      <p className="mb-3 text-[15px] leading-[1.45] [overflow-wrap:anywhere] [word-break:keep-all]">
        {leadParts(model, unbroken).map((p, i) =>
          p.strong ? (
            <b key={i} className="font-semibold">
              {p.text}
            </b>
          ) : (
            <Fragment key={i}>{p.text}</Fragment>
          ),
        )}
      </p>
      <MixResultTable
        model={model}
        selected={model.loadStarted ? selected : null}
        onSelect={setSelected}
        sampleHint={T.p95Of[view.selected]}
        uncounted={uncounted}
        colorOf={colorOf}
      />
      <MixReasons model={model} />
      {starts.length > 0 && <MixFlowStarts starts={starts} />}
    </PageSection>
  );
}
