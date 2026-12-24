// 리포트의 「요청별 목표와 실제」 절. 흐름만 나눈 run에는 흐름별 시작 횟수 한 줄만 보인다.
import { Fragment, useCallback, useMemo, useState } from "react";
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
import { MixPicture, type MixView } from "./MixPicture";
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

/** 조건에 따라 나가는 횟수가 달라 어느 줄에도 없는 요청의 이름. 이름이 같으면 주소를 덧붙인다. */
function uncountedNames(
  mix: ReportRequestMix | undefined,
  scenario: Scenario | null,
  addressOf: (stepId: string) => string | null,
): string[] {
  if (mix === undefined || scenario === null) return [];
  const listed = new Set(
    mix.rows.flatMap(({ row }) => ("steps" in row ? row.steps.map((s) => s.id) : [])),
  );
  const steps = mixTable(scenario).steps.filter(
    (s) => (s.uncounted === "if" || s.uncounted === "while") && !listed.has(s.id),
  );
  const uses = new Map<string, number>();
  for (const s of steps) uses.set(s.name, (uses.get(s.name) ?? 0) + 1);
  return steps.map((s) => {
    const address = (uses.get(s.name) ?? 0) > 1 ? addressOf(s.id) : null;
    return address === null ? s.name : T.sameNameLabel(s.name, address);
  });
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
  const addressOf = useCallback(
    (id: string) => {
      const step = stepMeta.get(id);
      return step === undefined ? null : `${step.method} ${step.url}`;
    },
    [stepMeta],
  );
  const model = useMemo(() => mixReportModel(report, addressOf), [report, addressOf]);
  const uncounted = useMemo(
    () => uncountedNames(report.request_mix, scenario, addressOf),
    [report.request_mix, scenario, addressOf],
  );
  const starts = report.flow_starts ?? [];
  if (report.request_mix && model !== null) {
    return (
      <TargetsAndActual
        mix={report.request_mix}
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
  mix,
  model,
  uncounted,
  view,
  starts,
}: {
  mix: ReportRequestMix;
  model: MixReportModel;
  uncounted: string[];
  view: SampleView;
  starts: ReportFlowStart[];
}) {
  const [selected, setSelected] = useState(() => firstRow(model));
  const [pictureView, setPictureView] = useState<MixView>("big");
  const [opened, setOpened] = useState(0);
  const openRow = (row: number) => {
    if (pictureView === "small") setOpened((n) => n + 1);
    setSelected(row);
    setPictureView("big");
  };
  const colored = useMemo(
    () =>
      shownRows(
        model.requests.map((r) => r.index),
        model.rows.map((r) => r.target),
      ),
    [model],
  );
  const colorOf = useCallback(
    (row: number): string => {
      const at = colored.indexOf(row);
      return at < 0 ? MIX_OTHER_COLOR : MIX_COLORS[at];
    },
    [colored],
  );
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
      {model.loadStarted && selected !== null && (
        <MixPicture
          mix={mix}
          model={model}
          selected={selected}
          onSelect={setSelected}
          colorOf={colorOf}
          sampleTag={view.tag}
          view={pictureView}
          onView={setPictureView}
          onOpen={openRow}
          opened={opened}
        />
      )}
      <MixResultTable
        model={model}
        selected={model.loadStarted && pictureView === "big" ? selected : null}
        onSelect={openRow}
        sampleHint={T.p95Of[view.selected]}
        uncounted={uncounted}
        colorOf={colorOf}
      />
      <MixReasons model={model} />
      {starts.length > 0 && <MixFlowStarts starts={starts} />}
    </PageSection>
  );
}
