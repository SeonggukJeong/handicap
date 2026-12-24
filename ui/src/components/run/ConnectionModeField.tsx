import { useId, useState, type ReactNode } from "react";
import type { ConnectionMode } from "../../api/connectionMode";
import { ko } from "../../i18n/ko";
import { connectionCloseSteps } from "../../scenario/connectionClose";
import type { Scenario } from "../../scenario/model";
import { Callout } from "../ui/Callout";
import type { LoadModelState } from "./loadModel";
import { newConnectionLoad, PORT_LIMIT } from "./portLimit";

const T = ko.connectionMode;

const NAMES_SHOWN = 3;
const NAME_LENGTH = 60;
const WARN_CLASS = "mt-2.5 !px-3 !text-[13px] !text-amber-900";

function shortName(name: string): string {
  const chars = Array.from(name);
  return chars.length > NAME_LENGTH ? `${chars.slice(0, NAME_LENGTH).join("")}…` : name;
}

function Picture({ children }: { children: ReactNode }) {
  return (
    <svg
      className="ml-auto hidden w-[230px] shrink-0 md:block"
      viewBox="0 0 230 52"
      aria-hidden="true"
    >
      {[1, 167].map((x) => (
        <rect key={x} x={x} y="14" width="62" height="24" rx="4" fill="#fff" stroke="#94a3b8" />
      ))}
      <text x="32" y="30" textAnchor="middle" className="fill-slate-600 text-[11px]">
        {T.picLoadgen}
      </text>
      <text x="198" y="30" textAnchor="middle" className="fill-slate-600 text-[11px]">
        {T.picServer}
      </text>
      {children}
    </svg>
  );
}

const REUSE_PICTURE = (
  <Picture>
    <path d="M63 26H167" stroke="#4f46e5" strokeWidth="3" />
    <circle cx="90" cy="26" r="4" fill="#4f46e5" />
    <circle cx="115" cy="26" r="4" fill="#4f46e5" />
    <circle cx="140" cy="26" r="4" fill="#4f46e5" />
  </Picture>
);

const FRESH_PICTURE = (
  <Picture>
    <path d="M63 18H167M63 26H167M63 34H167" stroke="#4f46e5" strokeWidth="1.5" />
    <circle cx="90" cy="18" r="3.5" fill="#4f46e5" />
    <circle cx="115" cy="26" r="3.5" fill="#4f46e5" />
    <circle cx="140" cy="34" r="3.5" fill="#4f46e5" />
  </Picture>
);

function Row(props: {
  radioName: string;
  value: ConnectionMode;
  copy: { title: string; desc: string; example: string };
  tag?: string;
  note?: string | null;
  picture: ReactNode;
  checked: boolean;
  onPick: () => void;
}) {
  const id = `${props.radioName}-${props.value}`;
  const descId = `${id}-desc`;
  const exampleId = `${id}-example`;
  const noteId = `${id}-note`;
  const describedBy = [descId, exampleId, props.note ? noteId : null]
    .filter((x) => x !== null)
    .join(" ");
  return (
    <div
      className={`relative flex gap-3 rounded-md border p-3 ${
        props.checked ? "border-accent-500 bg-accent-50" : "border-slate-200"
      }`}
    >
      <input
        type="radio"
        id={id}
        name={props.radioName}
        className="mt-[3px] h-4 w-4 shrink-0 accent-accent-600"
        checked={props.checked}
        aria-describedby={describedBy}
        onChange={props.onPick}
      />
      <div className="min-w-0">
        <div className="text-sm">
          <label
            htmlFor={id}
            className="font-semibold text-slate-900 after:absolute after:inset-0 after:content-['']"
          >
            {props.copy.title}
          </label>
          {props.tag && (
            <span className="ml-1.5 rounded bg-accent-100 px-1.5 py-px text-[11px] font-medium text-accent-800">
              {props.tag}
            </span>
          )}
        </div>
        <p id={descId} className="mt-0.5 text-sm text-slate-600">
          {props.copy.desc}
        </p>
        <p id={exampleId} className="mt-1.5 text-xs text-slate-700">
          {props.copy.example}
        </p>
        {props.note && (
          <p id={noteId} className="mt-2 text-xs font-medium text-amber-800">
            {props.note}
          </p>
        )}
      </div>
      {props.picture}
    </div>
  );
}

function Guide() {
  const G = T.guide;
  const heading = "mb-1 mt-3.5 font-bold first:mt-0";
  const cell = "border-b border-slate-200 px-2 py-1.5 align-top";
  return (
    <div className="mt-2 rounded-md border border-slate-200 bg-slate-50 px-4 py-3.5 text-[13px]">
      <h3 className={heading}>{G.whatTitle}</h3>
      <p className="text-slate-700">{G.what}</p>
      <h3 className={heading}>{G.casesTitle}</h3>
      <table className="w-full border-collapse">
        <thead>
          <tr>
            <th className={`${cell} w-[58%] text-left font-medium text-slate-500`}>{G.caseHead}</th>
            <th className={`${cell} text-left font-medium text-slate-500`}>{G.pickHead}</th>
          </tr>
        </thead>
        <tbody>
          {G.rows.map((row) => (
            <tr key={row.when}>
              <td className={cell}>{row.when}</td>
              <td className={cell}>{row.pick}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <h3 className={heading}>{G.wrongTitle}</h3>
      <p className="text-slate-700">{G.wrong}</p>
    </div>
  );
}

/** 「연결 방식」 절의 본문. 절 제목은 부모가 단다. */
export function ConnectionModeField(props: {
  value: ConnectionMode;
  onChange: (v: ConnectionMode) => void;
  scenario: Scenario | null; // 못 읽었으면 null — 헤더 알림만 없다
  loadState: LoadModelState;
  mixPlan: { peak_starts: number; total_seconds: number } | null; // 지금 값의 답(`fresh`)일 때만, 아니면 null
  availablePcs: number;
}) {
  const { value, onChange, scenario, loadState } = props;
  const radioName = useId();
  const questionId = `${radioName}-question`;
  const [guideOpen, setGuideOpen] = useState(false);

  const perIteration = value === "per_iteration";
  const load = perIteration
    ? newConnectionLoad(loadState, props.mixPlan, props.availablePcs)
    : null;
  const closeSteps = scenario ? connectionCloseSteps(scenario) : [];
  const rest = closeSteps.length - NAMES_SHOWN;

  return (
    <div className="[overflow-wrap:anywhere] [word-break:keep-all]">
      <p id={questionId} className="mb-0.5 text-sm font-semibold text-slate-900">
        {T.question}
      </p>
      <p className="mb-2.5 text-xs text-slate-500">{T.questionHint}</p>
      <div role="radiogroup" aria-labelledby={questionId} className="flex flex-col gap-2">
        <Row
          radioName={radioName}
          value="reuse"
          copy={T.reuse}
          tag={T.defaultTag}
          picture={REUSE_PICTURE}
          checked={!perIteration}
          onPick={() => onChange("reuse")}
        />
        <Row
          radioName={radioName}
          value="per_iteration"
          copy={T.perIteration}
          note={perIteration && loadState.loadModel === "closed" ? T.vuNote : null}
          picture={FRESH_PICTURE}
          checked={perIteration}
          onPick={() => onChange("per_iteration")}
        />
      </div>
      {load && load.perPc > PORT_LIMIT && (
        <Callout variant="warn" role="status" className={WARN_CLASS}>
          <b>{T.portWarnTitle}</b> {T.portWarnBody(load.peak, load.pcs, load.perPc)}
        </Callout>
      )}
      {closeSteps.length > 0 && (
        <Callout variant="warn" role="status" className={WARN_CLASS}>
          <b>
            {T.closeTitleLead(closeSteps.length)}
            <code className="rounded-[3px] bg-black/5 px-1 font-mono text-xs">{T.closeHeader}</code>
            {T.closeTitleTail}
          </b>{" "}
          {T.closeBody}
          <p className="mt-1 text-xs">
            <b>{T.closeStepsLabel}</b>{" "}
            {closeSteps
              .slice(0, NAMES_SHOWN)
              .map((s) => shortName(s.name))
              .join(", ")}
            {rest > 0 && T.closeStepsMore(rest)}
          </p>
        </Callout>
      )}
      <button
        type="button"
        className="mt-3 text-[13px] font-medium text-accent-700"
        aria-expanded={guideOpen}
        onClick={() => setGuideOpen((open) => !open)}
      >
        <span aria-hidden="true">{guideOpen ? "▾ " : "▸ "}</span>
        {T.guideToggle}
      </button>
      {guideOpen && <Guide />}
    </div>
  );
}
