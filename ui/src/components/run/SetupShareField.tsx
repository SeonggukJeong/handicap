import type { ReactNode } from "react";
import type { SetupShare } from "../../api/schemas";
import { ko } from "../../i18n/ko";
import { Callout } from "../ui/Callout";
import type { AutoSetupShare, SetupShareView } from "./setupShareView";

const T = ko.runDialog.setupShare;

function Names({ names }: { names: string[] }) {
  return <span className="font-mono break-all">{names.join(", ")}</span>;
}

function Row(props: {
  radioName: string;
  value: "unit" | "once" | "per_row";
  title: string;
  count: string | null;
  example: ReactNode;
  checked: boolean;
  disabled?: boolean;
  onPick: () => void;
  autoReason?: string | null; // 미리 골라 둔 이유
  children?: ReactNode;
}) {
  const id = `${props.radioName}-${props.value}`;
  const countId = `${id}-count`;
  const exampleId = `${id}-example`;
  const reasonId = `${id}-reason`;
  const describedBy = [
    props.count !== null ? countId : null,
    exampleId,
    props.autoReason ? reasonId : null,
  ]
    .filter((x) => x !== null)
    .join(" ");
  return (
    <div
      className={`relative flex items-start gap-3 rounded-lg border p-3 ${
        props.checked ? "border-accent-500 bg-accent-50" : "border-slate-200"
      }`}
    >
      <input
        type="radio"
        id={id}
        name={props.radioName}
        className="mt-0.5 h-3.5 w-3.5 shrink-0 accent-accent-600"
        checked={props.checked}
        disabled={props.disabled}
        aria-describedby={describedBy}
        onChange={props.onPick}
        // 미리 골라 둔 줄을 눌러도 「직접 고름」이다 — 이미 켜진 라디오는 change가 나지 않는다
        onClick={props.checked ? props.onPick : undefined}
      />
      <div className="flex min-w-0 flex-1 flex-col gap-0.5">
        <div className="flex items-baseline gap-3">
          <label
            htmlFor={id}
            className={`font-semibold after:absolute after:inset-0 after:content-[''] ${
              props.disabled ? "text-slate-400" : "text-slate-900"
            }`}
          >
            {props.title}
          </label>
          {props.count !== null && (
            <span
              id={countId}
              className="ml-auto shrink-0 whitespace-nowrap text-sm font-semibold tabular-nums text-slate-700"
            >
              {props.count}
            </span>
          )}
        </div>
        <span id={exampleId} className="text-xs text-slate-600">
          {props.example}
        </span>
        {props.autoReason && (
          <span id={reasonId} className="break-keep text-xs font-medium text-accent-700">
            {props.autoReason}
          </span>
        )}
        {props.children}
      </div>
    </div>
  );
}

export function SetupShareField(props: {
  view: SetupShareView;
  selected: SetupShare | null;
  auto?: AutoSetupShare | null; // `selected`가 사용자가 고른 것이 아니라 미리 골라 둔 것일 때
  onSelect: (v: SetupShare | null) => void;
  onSwitchToDetailed?: () => void; // 간단 모드 「상세 모드로 바꾸기」
  notices?: ReactNode; // 첫 줄을 골랐을 때만 그린다(SetupNotices)
  radioName: string; // 한 화면에 칸이 둘 생기지 않게
}) {
  const { view, selected, radioName } = props;
  const u = view.unit;
  const pr = view.perRow;
  const ready = pr.kind === "ready";
  const auto = props.auto ?? null;

  const perUnitCount =
    view.perUnit.count === null ? null : T.runs(view.perUnit.count, view.perUnit.max);
  const perRowCount = pr.kind === "ready" && pr.count !== null ? T.runs(pr.count, false) : null;

  // 고른 줄 아래: 바인딩 안내들 → 풀 모드 안내(둘째·셋째 줄 공통)
  const sharedNotes =
    selected === "once" || selected === "per_row" ? (
      <>
        {view.bindingNotes.map((b, i) => (
          <span key={`${i}-${b.datasetName}`} className="text-xs text-slate-500">
            {selected === "per_row"
              ? T.bindingPerRow(b.datasetName, u)
              : T.bindingOnce(b.datasetName)}
            {b.extraColumns ? T.bindingExtra : ""}
          </span>
        ))}
        {view.poolNote && <span className="text-xs text-slate-500">{T.poolNote(u)}</span>}
      </>
    ) : null;

  let perRowExtra: ReactNode = null;
  if (pr.kind === "ready") {
    perRowExtra = (
      <>
        {selected === "per_row" && pr.truncated && pr.rows !== null && pr.count !== null && (
          <span className="text-xs text-slate-500">{T.manyRows(pr.rows, pr.count, u)}</span>
        )}
        <span className="text-xs text-slate-500">
          {T.varyingLabel}
          <Names names={pr.varying} />
          {pr.fixed.length > 0 && (
            <>
              {T.fixedLabel}
              <Names names={pr.fixed} />
            </>
          )}
        </span>
      </>
    );
  }

  let perRowExample: ReactNode;
  switch (pr.kind) {
    case "ready":
      perRowExample = T.perRowExample(pr.count);
      break;
    case "unconnected":
      perRowExample = (
        <>
          {T.unconnectedLead}
          <Names names={pr.vars} />
          {T.unconnectedTail}
        </>
      );
      break;
    case "simple":
      perRowExample = (
        <>
          {T.simpleGuide}{" "}
          <button
            type="button"
            className="relative z-10 text-accent-700 underline"
            onClick={props.onSwitchToDetailed}
          >
            {T.switchToDetailed}
          </button>
        </>
      );
      break;
    default:
      perRowExample = T.noVars;
  }

  return (
    <div>
      <p className="mb-2 text-sm text-slate-700">{T.question}</p>
      <div className="flex max-w-2xl flex-col gap-2">
        <Row
          radioName={radioName}
          value="unit"
          title={T.perUnitTitle(u)}
          count={perUnitCount}
          example={T.perUnitExample(u, view.perUnit.count)}
          checked={selected === null}
          onPick={() => props.onSelect(null)}
        >
          {selected === null && props.notices}
        </Row>
        <Row
          radioName={radioName}
          value="once"
          title={T.onceTitle}
          count={T.runs(1, false)}
          example={T.onceExample}
          checked={selected === "once"}
          onPick={() => props.onSelect("once")}
          autoReason={auto?.share === "once" ? T.autoOnce(u) : null}
        >
          {selected === "once" && sharedNotes}
        </Row>
        {pr.kind !== "hidden" && (
          <Row
            radioName={radioName}
            value="per_row"
            title={T.perRowTitle}
            count={perRowCount}
            example={perRowExample}
            checked={selected === "per_row"}
            disabled={!ready}
            onPick={() => props.onSelect("per_row")}
            autoReason={auto?.share === "per_row" ? T.autoPerRow(auto.rows, auto.units, u) : null}
          >
            {perRowExtra}
            {selected === "per_row" && sharedNotes}
          </Row>
        )}
      </div>
      {view.sameValuesHint && view.perUnit.count !== null && (
        <Callout variant="info" className="mt-2 max-w-2xl">
          {T.sameValues(view.perUnit.count, view.perUnit.max)}
        </Callout>
      )}
    </div>
  );
}

/** 부하 모델 칸 아래의 한 줄 — 고른 방식으로 준비가 몇 번 나가는지. */
export function SetupRunsLine(props: {
  view: SetupShareView;
  selected: SetupShare | null;
  onChange: () => void;
}) {
  const { view, selected } = props;
  const c = view.selectedCount;
  const title =
    selected === null
      ? T.perUnitTitle(view.unit)
      : selected === "once"
        ? T.onceTitle
        : T.perRowTitle;
  return (
    <p className="mt-2 mb-3 text-sm text-slate-700">
      {c.count === null ? (
        T.runsLineUnknown(title)
      ) : (
        <>
          {T.runsLineLead}
          <b className="tabular-nums">{T.runsLineCount(c.count, c.max)}</b>
          {T.runsLineTail}
        </>
      )}
      <button type="button" className="text-accent-700 underline" onClick={props.onChange}>
        {T.change}
      </button>
    </p>
  );
}
