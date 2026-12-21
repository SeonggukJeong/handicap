import { Fragment, useState, type ReactNode } from "react";
import {
  CODES_FIRST_ROWS,
  CODES_SUMMARY_TOP,
  codesSummary,
  isLongValue,
  visibleText,
  type FailureCodeRow,
  type FieldBranch,
  type StepCodesView,
} from "../../report/failureFields";
import { ko } from "../../i18n/ko";
import { HelpTip } from "../HelpTip";

const t = ko.report.failureFields;
const n = (v: number) => v.toLocaleString("en-US");
const BRANCH_LABEL: Record<FieldBranch, string> = {
  no_body: t.branchNoBody,
  not_json: t.branchNotJson,
  missing: t.branchMissing,
  not_scalar: t.branchNotScalar,
};
// 서버가 준 글자는 React 글자 노드로만, `<bdi>`로 감싸 방향 글자가 이웃 칸을 끌지 않게.
const Shown = ({ s }: { s: string }) => <bdi>{visibleText(s)}</bdi>;
const COUNT = "tabular-nums font-semibold text-red-700";
const CHIP =
  "whitespace-nowrap rounded bg-amber-100 px-1 py-px font-sans text-[11px] text-amber-800";
const LINK = "font-sans text-[11px] text-accent-700 underline decoration-dotted underline-offset-2";

type Props = { view: StepCodesView; stepName: string; colSpan: number };
type CountsView = Extract<StepCodesView, { kind: "counts" }>;

function summaryPieces(v: CountsView): ReactNode[] {
  const s = codesSummary(v, CODES_SUMMARY_TOP);
  const out: ReactNode[] = s.top.map((c, i) => (
    <Fragment key={`c${i}`}>
      {/* 코드와 건수는 한 덩어리 — 줄이 코드·건수 사이에서 갈라지면 이웃 코드의 건수로 읽힌다 */}
      <span className="whitespace-nowrap">
        <span className="font-mono">
          <Shown s={c.value} />
        </span>{" "}
        <b className={COUNT}>{n(c.count)}</b>
      </span>
      {i === s.top.length - 1 && s.more > 0 ? ` ${t.more(s.more)}` : ""}
    </Fragment>
  ));
  if (s.unextracted > 0)
    out.push(
      <span key="u" className="whitespace-nowrap">
        {t.unextractedShort} <b className={COUNT}>{n(s.unextracted)}</b>
      </span>,
    );
  if (s.other > 0)
    out.push(
      <span key="o" className="whitespace-nowrap">
        {t.otherShort} <b className={COUNT}>{n(s.other)}</b>
      </span>,
    );
  return out;
}

export function FailureCodesRows({ view, stepName, colSpan }: Props) {
  const [open, setOpen] = useState(false);
  const [all, setAll] = useState(false);
  const [full, setFull] = useState<ReadonlySet<string>>(new Set());
  const toggleFull = (k: string) =>
    setFull((p) => {
      const next = new Set(p);
      if (!next.delete(k)) next.add(k);
      return next;
    });

  if (view.kind === "unrecorded") {
    return (
      <tr className="border-b border-slate-100">
        <td colSpan={colSpan} className="p-0">
          <div className="sticky left-0 w-[100cqw] max-w-full whitespace-normal pb-2 pl-6 pr-4 text-xs text-slate-500">
            {t.unrecorded}
          </div>
        </td>
      </tr>
    );
  }

  const hasMsg = view.messagePath !== undefined;
  const head = t.summaryHead(view.codes.length);
  const pieces = summaryPieces(view);
  const shownCodes = all ? view.codes : view.codes.slice(0, CODES_FIRST_ROWS);
  const tableCols = hasMsg ? 3 : 2;

  // 값 하나 + 잘림 칩 + (긴 값이면) 3줄 접기·전체 보기.
  const valueCell = (key: string, text: string, truncated: boolean) => {
    const shown = visibleText(text);
    const long = isLongValue(shown);
    const isFull = full.has(key);
    return (
      <>
        {long && !isFull ? (
          <div className="line-clamp-3 [overflow-wrap:anywhere]">
            <Shown s={text} />
          </div>
        ) : (
          // 글자만 자른다(쌓인 결합 부호) — 단추·칩은 이 상자 밖이라 포커스 테두리가 잘리지 않는다.
          <span className="inline-block max-w-full overflow-hidden align-bottom">
            <Shown s={text} />
          </span>
        )}{" "}
        {truncated && <span className={CHIP}>{t.truncated(view.maxChars)}</span>}
        {long && (
          <>
            {" "}
            <button
              type="button"
              aria-expanded={isFull}
              onClick={() => toggleFull(key)}
              className={LINK}
            >
              {isFull ? t.showLess : t.showFull}
            </button>
          </>
        )}
      </>
    );
  };

  const messageCell = (c: FailureCodeRow, rk: string) => {
    const m = c.message;
    if (m === undefined) return null;
    if (m.state === "no_message") return <span className="text-slate-500">{t.noMessage}</span>;
    if (m.state === "unknown")
      return (
        <>
          <span className="text-slate-500">{t.unknown}</span>
          <HelpTip label={t.unknown}>{t.unknownHelp(view.maxValues)}</HelpTip>
        </>
      );
    if (m.state === "same")
      return (
        <>
          <span className="mr-1.5 rounded bg-slate-200 px-1 py-px text-[11px] text-slate-700">
            {t.same}
          </span>
          {valueCell(`m${rk}`, m.text, m.truncated)}
        </>
      );
    const chip = (
      <span className="mr-1.5 rounded bg-amber-100 px-1 py-px text-[11px] text-amber-800">
        {t.varies}
      </span>
    );
    if (m.first.kind === "no_message")
      return (
        <>
          {chip}
          <span className="text-slate-500">{t.firstNoMessage}</span>
        </>
      );
    if (m.first.kind === "unrecorded")
      return (
        <>
          {chip}
          <span className="text-slate-500">{t.firstUnrecorded}</span>
        </>
      );
    return (
      <>
        {chip}
        <span className="text-slate-500">{t.firstReceived}</span>{" "}
        {valueCell(`m${rk}`, m.first.text, m.first.truncated)}
      </>
    );
  };

  const branchRows = [
    ...view.branches.map((b) => ({
      key: b.branch as string,
      label: <>{BRANCH_LABEL[b.branch]}</>,
      note: b.branch === "no_body" ? t.branchNoBodyNote : null,
      count: b.count,
    })),
    ...(view.other > 0
      ? [
          {
            key: "other",
            label: <>{t.otherShort}</>,
            note: t.otherNote(view.maxValues),
            count: view.other,
          },
        ]
      : []),
  ];

  return (
    <>
      <tr className={open ? undefined : "border-b border-slate-100"}>
        <td colSpan={colSpan} className="p-0">
          <div
            className={`sticky left-0 w-[100cqw] max-w-full whitespace-normal ${open ? "pb-1" : "pb-2"} pl-6 pr-4`}
          >
            <button
              type="button"
              aria-expanded={open}
              aria-label={head}
              onClick={() => setOpen((v) => !v)}
              className={`flex items-baseline gap-2 rounded text-left text-xs text-slate-600 ${open ? "" : "w-full min-w-0 hover:bg-slate-50"}`}
            >
              <span className="shrink-0 font-medium text-accent-700">
                <span aria-hidden="true">{open ? "▾ " : "▸ "}</span>
                {head}
              </span>
              {!open && (
                <span className="min-w-0 truncate">
                  {pieces.map((p, i) => (
                    <Fragment key={i}>
                      {i > 0 && t.sep}
                      {p}
                    </Fragment>
                  ))}
                </span>
              )}
            </button>
          </div>
        </td>
      </tr>
      {open && (
        <tr className="border-b border-slate-100 bg-slate-50">
          <td colSpan={colSpan} className="p-0">
            <div className="sticky left-0 w-[100cqw] max-w-full whitespace-normal px-6 py-2">
              <p className="mb-1.5 text-xs text-slate-500 [overflow-wrap:anywhere]">
                {t.codePathLabel}
                <code className="font-mono text-slate-700">
                  <Shown s={view.codePath} />
                </code>
                {hasMsg && (
                  <>
                    {t.messagePathLabel}
                    <code className="font-mono text-slate-700">
                      <Shown s={view.messagePath ?? ""} />
                    </code>
                  </>
                )}
                {t.limits(view.maxValues, view.maxChars)}
              </p>
              <table className="max-w-full text-xs" aria-label={t.listLabel(stepName)}>
                <thead className="text-slate-500">
                  <tr>
                    <th className="pb-0.5 pr-6 text-left font-medium">{t.colCode}</th>
                    <th className="pb-0.5 pr-6 text-right font-medium whitespace-nowrap">
                      {t.colCount}
                    </th>
                    {hasMsg && <th className="pb-0.5 text-left font-medium">{t.colMessage}</th>}
                  </tr>
                </thead>
                <tbody className="align-top">
                  {shownCodes.map((c, i) => {
                    // 펼침 상태는 줄 위치가 아니라 값으로 — 기준을 바꿔 순서가 달라져도 같은 값이 펼쳐진 채.
                    const rk = `${c.truncated ? 1 : 0}:${c.value}`;
                    return (
                      <tr key={i}>
                        <td className="py-0.5 pr-6 font-mono">
                          <div className="max-w-[24rem] [overflow-wrap:anywhere]">
                            {valueCell(`c${rk}`, c.value, c.truncated)}
                          </div>
                        </td>
                        <td className={`py-0.5 pr-6 text-right whitespace-nowrap ${COUNT}`}>
                          {n(c.count)}
                        </td>
                        {hasMsg && (
                          <td className="py-0.5">
                            <div className="max-w-[36rem] [overflow-wrap:anywhere]">
                              {messageCell(c, rk)}
                            </div>
                          </td>
                        )}
                      </tr>
                    );
                  })}
                </tbody>
                {view.codes.length > CODES_FIRST_ROWS && (
                  <tbody>
                    <tr>
                      <td colSpan={tableCols} className="pt-1">
                        <button
                          type="button"
                          aria-expanded={all}
                          onClick={() => setAll((v) => !v)}
                          className="rounded text-xs text-accent-700 underline decoration-dotted underline-offset-2"
                        >
                          {all ? t.showFirst : t.showAll(view.codes.length)}
                        </button>
                      </td>
                    </tr>
                  </tbody>
                )}
                {branchRows.length > 0 && (
                  <tbody className="border-t border-slate-200 align-top text-slate-600">
                    {branchRows.map((b, i) => (
                      <tr key={b.key}>
                        <td className={`${i === 0 ? "pt-1" : "py-0.5"} pr-6`}>
                          {b.label}
                          {b.note !== null && (
                            <>
                              {" "}
                              <span className="text-slate-400">{b.note}</span>
                            </>
                          )}
                          {b.key === "other" && (
                            <HelpTip label={t.otherShort}>{t.otherHelp(view.maxValues)}</HelpTip>
                          )}
                        </td>
                        <td
                          className={`${i === 0 ? "pt-1" : "py-0.5"} pr-6 text-right tabular-nums`}
                        >
                          {n(b.count)}
                        </td>
                        {hasMsg && <td />}
                      </tr>
                    ))}
                  </tbody>
                )}
              </table>
              {view.other > 0 && (
                <p
                  role="note"
                  className="mt-2 max-w-[44rem] rounded-md border border-amber-300 bg-amber-50 px-3 py-1.5 text-xs text-amber-800"
                >
                  {t.otherHint(view.other)}
                </p>
              )}
            </div>
          </td>
        </tr>
      )}
    </>
  );
}
