import { useEffect, useMemo, useState } from "react";
import { ko } from "../../i18n/ko";
import {
  BODY_CHECK_LIMITS,
  bodyDraftIssue,
  bodyCheckIssueText,
  bodyLines,
  opAllowsBodyText,
  opAllowsIgnoreCase,
  opAllowsTrim,
  opValueKind,
  type BodyCheckIssue,
} from "../../scenario/bodyCheck";
import {
  allSteps,
  flattenHttpSteps,
  type BodyCheckOp,
  type BodyLine,
  type HttpStep,
} from "../../scenario/model";
import { useScenarioEditor } from "../../scenario/store";
import { Input } from "../ui/Input";
import { Select } from "../ui/Select";

/** 비교 고르기 순서(목업 ②) — 짝끼리 붙여 둔다. */
const OP_ORDER: ReadonlyArray<BodyCheckOp> = [
  "exists",
  "not_exists",
  "empty",
  "not_empty",
  "eq",
  "ne",
  "contains",
  "not_contains",
  "one_of",
  "not_one_of",
  "matches",
  "not_matches",
  "gt",
  "gte",
  "lt",
  "lte",
];

/** 「+ 본문 검사 추가」가 만드는 초안 — 대상 JSON 경로·경로 빈 글자·비교 같음·값 빈 글자. */
const NEW_LINE: BodyLine = { kind: "body", path: "", op: "eq", value: "" };

const ROW = "flex min-w-0 flex-col gap-1.5 rounded-md border p-2 text-xs";
const ROW_OK = "border-slate-200 bg-slate-50";
const ROW_BAD = "border-red-300 bg-red-50";
const BTN = "rounded border border-slate-300 bg-white text-xs disabled:opacity-50";

type Field = "path" | "op" | "value";

/** 문제가 어느 칸 때문인지 — 그 칸에 aria-invalid. */
function issueField(issue: BodyCheckIssue): Field | null {
  switch (issue) {
    case "path_len":
    case "path_syntax":
      return "path";
    case "target_op":
    case "regex_lines":
      return "op";
    case "ignore_case_na":
    case "trim_na":
    case "too_many":
      return null;
    default:
      return "value";
  }
}

/** 비교를 바꾼 줄 — 값 모양을 새 비교에 맞추고 받지 않는 옵션은 뺀다. */
function withOp(line: BodyLine, op: BodyCheckOp): BodyLine {
  const kind = opValueKind(op);
  const v = line.value;
  const next: BodyLine = { kind: "body", op };
  if (line.path !== undefined) next.path = line.path;
  if (kind === "list") {
    next.value = Array.isArray(v) ? v : typeof v === "string" && v !== "" ? [v] : [];
  } else if (kind !== "none") {
    const first = Array.isArray(v) ? v[0] : v;
    next.value = typeof first === "string" ? first : first == null ? "" : String(first);
  }
  if (line.ignore_case === true && opAllowsIgnoreCase(op)) next.ignore_case = true;
  if (line.trim === true && opAllowsTrim(op)) next.trim = true;
  return next;
}

/** 역따옴표로 감싼 조각은 `<code>`로(사유 글의 `(?=` 같은 문법 조각). */
function IssueText({ text }: { text: string }) {
  const parts = text.split("`");
  return (
    <p className="pl-[26px] text-red-700">
      {parts.map((p, i) => (i % 2 === 1 ? <code key={i}>{p}</code> : p))}
    </p>
  );
}

export function BodyCheckEditor({ step }: { step: HttpStep }) {
  // 초안 맵을 구독해 다시 그리고(건드림 표시는 초안과 함께만 바뀐다), 건드림 판정은 store 액션 하나로.
  const drafts = useScenarioEditor((s) => s.bodyDrafts);
  const isTouched = useScenarioEditor((s) => s.isBodyDraftTouched);
  const setBodyDraft = useScenarioEditor((s) => s.setBodyDraft);
  const setStepBodyCheck = useScenarioEditor((s) => s.setStepBodyCheck);
  const yamlError = useScenarioEditor((s) => s.yamlError);
  const locked = yamlError !== null;
  // 시나리오 전체 정규식 줄 상한은 모든 http 스텝(준비·중첩 포함)을 본다.
  const model = useScenarioEditor((s) => s.model);
  const httpSteps = useMemo(() => (model ? flattenHttpSteps(allSteps(model)) : []), [model]);
  const issueAt = (index: number, l: BodyLine) => bodyDraftIssue(httpSteps, step.id, index, l);

  const lines = bodyLines(step.assert);
  const count = lines.length;
  const keyOf = (i: number) => `${step.id}:${i}`;
  const rows: Array<{ index: number; line: BodyLine; touched: boolean }> = lines.map((l, i) => {
    const d = drafts[keyOf(i)];
    return { index: i, line: d ?? l, touched: isTouched(step.id, i) };
  });
  const pending = drafts[keyOf(count)];
  if (pending !== undefined) {
    rows.push({ index: count, line: pending, touched: isTouched(step.id, count) });
  }

  // 쓰기 규칙: 올바른 줄만 YAML에 쓰고 초안을 지운다. 잘못된 줄은 초안으로만 둔다 — 쓰면 dispatch가
  // 문서를 바꾼 뒤 Zod 실패로 yamlError만 세워 문서↔모델이 어긋난다(ui/src/scenario/CLAUDE.md).
  const update = (index: number, next: BodyLine) => {
    if (issueAt(index, next) === null) {
      setStepBodyCheck(step.id, index, next);
      if (useScenarioEditor.getState().yamlError === null) setBodyDraft(step.id, index, null);
    } else {
      setBodyDraft(step.id, index, next);
    }
  };
  // 상한으로 막혔던 초안이 다른 곳 편집으로 상한 아래가 되면 바로 쓴다 — 빨갛지 않은 초안을 남겨 두면
  // 저장 때 조용히 사라진다(그때까지 store는 그 초안을 고칠 곳으로 센다). 한 번에 한 줄, 쓰면 초안이 지워져
  // 다시 그린 뒤 다음 줄을 본다.
  useEffect(() => {
    if (locked) return;
    const stale = rows.find(
      (r) => r.touched && drafts[keyOf(r.index)] !== undefined && issueAt(r.index, r.line) === null,
    );
    if (stale) update(stale.index, stale.line);
  });
  // × 로 줄을 지우면 뒤 줄이 앞으로 당겨진다 — 줄 안 상태(「값 더하기」 글자)를 물려받지 않게
  // 지울 때마다 줄 key를 새로 만든다.
  const [removals, setRemovals] = useState(0);
  const remove = (index: number) => {
    setRemovals((n) => n + 1);
    if (index >= count) setBodyDraft(step.id, index, null);
    else setStepBodyCheck(step.id, index, null);
  };
  const addable = !locked && pending === undefined && count < BODY_CHECK_LIMITS.max_per_step;

  return (
    <div className="mt-1 flex min-w-0 flex-col gap-2 border-t border-slate-200 pt-2">
      <div className="flex items-center justify-between gap-2">
        <span className="text-xs text-slate-600">{ko.editor.bodyCheckLabel}</span>
        <span className="text-[11px] text-slate-500">{ko.editor.bodyCheckAllMustPass}</span>
      </div>
      {rows.map((r) => (
        <BodyCheckRow
          key={`${step.id}:${r.index}:${removals}`}
          n={r.index + 1}
          line={r.line}
          issue={r.touched ? issueAt(r.index, r.line) : null}
          locked={locked}
          onChange={(next) => update(r.index, next)}
          onRemove={() => remove(r.index)}
        />
      ))}
      <button
        type="button"
        className={`self-start px-2 py-1 ${BTN}`}
        disabled={!addable}
        onClick={() => setBodyDraft(step.id, count, NEW_LINE, false)}
      >
        {ko.editor.bodyCheckAdd}
      </button>
      <p className="text-xs text-slate-500">{ko.editor.bodyCheckFootnote}</p>
    </div>
  );
}

function BodyCheckRow({
  n,
  line,
  issue,
  locked,
  onChange,
  onRemove,
}: {
  n: number;
  line: BodyLine;
  /** 건드린 줄의 첫 문제(건드리지 않았으면 null). */
  issue: BodyCheckIssue | null;
  locked: boolean;
  onChange: (next: BodyLine) => void;
  onRemove: () => void;
}) {
  const [newItem, setNewItem] = useState("");
  const bad = issue !== null;
  const badField = issue !== null ? issueField(issue) : null;
  const target = line.path === undefined ? "body" : "path";
  const kind = opValueKind(line.op);
  const ops = target === "body" ? OP_ORDER.filter(opAllowsBodyText) : OP_ORDER;
  const v = line.value;
  const text = Array.isArray(v) ? "" : typeof v === "string" ? v : v == null ? "" : String(v);
  const list = Array.isArray(v) ? v.map((x) => (typeof x === "string" ? x : String(x))) : [];
  const listFull = list.length >= BODY_CHECK_LIMITS.one_of_max;
  const canAddItem = !locked && !listFull && newItem !== "";

  const setTarget = (t: string) => {
    if (t === target) return;
    if (t === "body") {
      const op = opAllowsBodyText(line.op) ? line.op : "contains";
      const rest: BodyLine = { ...line };
      delete rest.path;
      onChange(withOp(rest, op));
    } else {
      onChange({ ...line, path: "" });
    }
  };
  const setFlag = (key: "ignore_case" | "trim", on: boolean) => {
    const next: BodyLine = { ...line };
    if (on) next[key] = true;
    else delete next[key];
    onChange(next);
  };
  const addItem = () => {
    if (!canAddItem) return;
    if (!list.includes(newItem)) onChange({ ...line, value: [...list, newItem] });
    setNewItem("");
  };

  return (
    <div
      role="group"
      aria-label={ko.editor.bodyCheckLineAria(n)}
      className={`${ROW} ${bad ? ROW_BAD : ROW_OK}`}
    >
      <div className="flex items-center gap-1.5">
        <span
          className={`w-5 shrink-0 text-center font-mono text-[11px] ${bad ? "text-red-700" : "text-slate-500"}`}
        >
          {n}
        </span>
        <div className="min-w-0 flex-1">
          <Select
            size="sm"
            compact
            aria-label={ko.editor.bodyCheckTargetAria}
            value={target}
            disabled={locked}
            onChange={(e) => setTarget(e.target.value)}
          >
            <option value="path">{ko.editor.bodyCheckTargetPath}</option>
            <option value="body">{ko.editor.bodyCheckTargetBody}</option>
          </Select>
        </div>
        <button
          type="button"
          aria-label={ko.editor.bodyCheckRemove(n)}
          disabled={locked}
          className="shrink-0 rounded px-1 text-sm leading-none text-slate-500 hover:text-red-600 disabled:opacity-50"
          onClick={onRemove}
        >
          ×
        </button>
      </div>
      {target === "path" && (
        <div className="pl-[26px]">
          <Input
            size="sm"
            compact
            className="font-mono"
            aria-label={ko.editor.bodyCheckPathAria}
            placeholder={ko.editor.bodyCheckPathPlaceholder}
            aria-invalid={badField === "path" ? true : undefined}
            value={line.path ?? ""}
            disabled={locked}
            onChange={(e) => onChange({ ...line, path: e.target.value })}
          />
        </div>
      )}
      <div className="pl-[26px]">
        <Select
          size="sm"
          compact
          aria-label={ko.editor.bodyCheckOpAria}
          aria-invalid={badField === "op" ? true : undefined}
          value={line.op}
          disabled={locked}
          onChange={(e) => onChange(withOp(line, e.target.value as BodyCheckOp))}
        >
          {ops.map((op) => (
            <option key={op} value={op}>
              {ko.editor.bodyCheckOp[op]}
            </option>
          ))}
        </Select>
      </div>
      {kind === "list" ? (
        <>
          {list.length > 0 && (
            <ul
              tabIndex={0}
              aria-label={ko.editor.bodyCheckListAria}
              className="flex max-h-[84px] flex-wrap gap-1 overflow-auto pl-[26px]"
            >
              {list.map((x, i) => (
                <li
                  key={i}
                  // 긴 값도 줄 폭 안에 — 글자는 잘라 보이고 전체는 title로(목업에 없는 극단값 대응)
                  className="inline-flex max-w-full items-center gap-1 rounded-full border border-slate-300 bg-white py-0.5 pl-2.5 pr-1 font-mono text-xs"
                >
                  <span className="min-w-0 truncate" title={x}>
                    {x}
                  </span>
                  <button
                    type="button"
                    aria-label={ko.editor.bodyCheckListRemove(x)}
                    disabled={locked}
                    className="shrink-0 rounded-full px-1 text-sm leading-none text-slate-500 hover:text-red-600 disabled:opacity-50"
                    onClick={() => onChange({ ...line, value: list.filter((_, j) => j !== i) })}
                  >
                    ×
                  </button>
                </li>
              ))}
            </ul>
          )}
          {listFull ? (
            <p className="pl-[26px] text-slate-500">
              {ko.editor.bodyCheckListFull(BODY_CHECK_LIMITS.one_of_max)}
            </p>
          ) : null}
          <div className="flex gap-1.5 pl-[26px]">
            <div className="min-w-0 flex-1">
              <Input
                size="sm"
                compact
                aria-label={ko.editor.bodyCheckListAdd}
                placeholder={ko.editor.bodyCheckListAdd}
                aria-invalid={badField === "value" ? true : undefined}
                value={newItem}
                disabled={locked || listFull}
                onChange={(e) => setNewItem(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") {
                    e.preventDefault();
                    addItem();
                  }
                }}
              />
            </div>
            <button
              type="button"
              className={`shrink-0 px-2 py-0.5 ${BTN}`}
              disabled={!canAddItem}
              onClick={addItem}
            >
              {ko.common.add}
            </button>
          </div>
        </>
      ) : kind !== "none" ? (
        <div className={kind === "number" ? "w-24 pl-[26px]" : "pl-[26px]"}>
          <Input
            size="sm"
            compact
            numeric={kind === "number"}
            className={kind === "regex" ? "font-mono" : undefined}
            aria-label={ko.editor.bodyCheckValueAria}
            aria-invalid={badField === "value" ? true : undefined}
            value={text}
            disabled={locked}
            onChange={(e) => onChange({ ...line, value: e.target.value })}
          />
        </div>
      ) : null}
      {issue !== null && <IssueText text={bodyCheckIssueText(issue)} />}
      {line.op === "not_exists" && (
        <p className="pl-[26px] text-slate-500">{ko.editor.bodyCheckNotJsonNote}</p>
      )}
      {(opAllowsIgnoreCase(line.op) || opAllowsTrim(line.op)) && (
        <div className="flex flex-wrap gap-x-3 gap-y-1 pl-[26px] text-slate-600">
          {opAllowsIgnoreCase(line.op) && (
            <label className="inline-flex items-center gap-1">
              <input
                type="checkbox"
                checked={line.ignore_case === true}
                disabled={locked}
                onChange={(e) => setFlag("ignore_case", e.target.checked)}
              />
              {ko.editor.bodyCheckIgnoreCase}
            </label>
          )}
          {opAllowsTrim(line.op) && (
            <label className="inline-flex items-center gap-1">
              <input
                type="checkbox"
                checked={line.trim === true}
                disabled={locked}
                onChange={(e) => setFlag("trim", e.target.checked)}
              />
              {ko.editor.bodyCheckTrim}
            </label>
          )}
        </div>
      )}
    </div>
  );
}
