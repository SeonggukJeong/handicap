import { Fragment, useEffect, useId, useRef, useState } from "react";
import { useJenniferDomains } from "../../api/hooks";
import type { Baseline, Baselines, JenniferConnection } from "../../api/jennifer";
import type { JenniferRunConfig } from "../../api/schemas";
import {
  baselineSummary,
  baselineSummaryParts,
  selectionFromConfig,
  selectionToConfig,
  type JenniferSelection,
} from "../../jennifer/selection";
import { ko } from "../../i18n/ko";
import { Callout } from "../ui/Callout";
import { Input } from "../ui/Input";
import { Segmented } from "../ui/Segmented";

type Registered = Extract<JenniferConnection, { registered: true }>;

export type JenniferFieldsValue =
  | {
      kind: "selection";
      selection: JenniferSelection;
      baselineEdits: Baselines;
      /** 숫자가 아니어서 `baselineEdits`에 NaN으로 든 칸의 적은 글자. 키는 `${도메인}:${칸}`. */
      invalidText?: Record<string, string>;
    }
  | { kind: "orphan"; config: JenniferRunConfig };

const MAX_DOMAINS = 64;
const BASELINE_MIN = 1;
const BASELINE_MAX = 10_000_000;

type BaselineField = keyof Baseline;
const FIELDS: ReadonlyArray<{ key: BaselineField; label: string }> = [
  { key: "mem_request_mb", label: ko.jennifer.memRequest },
  { key: "mem_limit_mb", label: ko.jennifer.memLimit },
  { key: "cpu_request_m", label: ko.jennifer.cpuRequest },
  { key: "cpu_limit_m", label: ko.jennifer.cpuLimit },
];

const NONE_VALUE: JenniferFieldsValue = {
  kind: "selection",
  selection: { mode: "none" },
  baselineEdits: {},
};

function baselineValueValid(n: number | undefined): boolean {
  return n === undefined || (Number.isInteger(n) && n >= BASELINE_MIN && n <= BASELINE_MAX);
}

/** 빈 칸 = 값 없음(undefined), 숫자 아닌 글자 = NaN(오류), 그 밖에는 숫자. */
function parseBaselineText(text: string): number | undefined {
  if (text === "") return undefined;
  return /^[0-9]+$/.test(text) ? Number(text) : NaN;
}

function entryInvalid(b: Baseline): boolean {
  return FIELDS.some((f) => !baselineValueValid(b[f.key]));
}

function sameBaseline(a: Baseline, b: Baseline): boolean {
  return FIELDS.every((f) => a[f.key] === b[f.key]);
}

// eslint-disable-next-line react-refresh/only-export-components
export function jenniferErrors(v: JenniferFieldsValue): string[] {
  if (v.kind === "orphan") return [];
  const out: string[] = [];
  if (v.selection.mode === "selected") {
    const n = v.selection.domainIds.length;
    if (n === 0) out.push(ko.jennifer.selectedNeedsOne);
    if (n > MAX_DOMAINS) out.push(ko.jennifer.selectedTooMany);
  }
  if (Object.values(v.baselineEdits).some(entryInvalid)) out.push(ko.jennifer.baselineRange);
  return out;
}

// eslint-disable-next-line react-refresh/only-export-components
export function initialJenniferValue(
  cfg: JenniferRunConfig | undefined,
  connection: { id: number } | null,
): JenniferFieldsValue {
  if (cfg === undefined) return NONE_VALUE;
  const r = selectionFromConfig(cfg, connection?.id);
  if (r.kind === "orphan") return { kind: "orphan", config: cfg };
  return { kind: "selection", selection: r.selection, baselineEdits: {} };
}

// eslint-disable-next-line react-refresh/only-export-components
export function jenniferConfigOf(
  v: JenniferFieldsValue,
  connectionId: number | undefined,
): JenniferRunConfig | undefined {
  if (v.kind === "orphan") return v.config;
  if (connectionId === undefined) return undefined;
  return selectionToConfig(v.selection, connectionId);
}

const LINK = "text-xs leading-[18px] text-accent-600 underline";
const NOTE = "text-xs leading-[18px] text-slate-500";

function textOf(n: number | undefined): string {
  return n === undefined || Number.isNaN(n) ? "" : String(n);
}

const fieldKey = (id: number, key: BaselineField) => `${id}:${key}`;

type FieldsProps = {
  connection: Registered | null;
  value: JenniferFieldsValue;
  onChange: (v: JenniferFieldsValue) => void;
  saveNoteKey: "run" | "schedule";
};

export function JenniferCollectFields(props: FieldsProps) {
  return <JenniferCollectFieldsBody key={props.connection?.id ?? "none"} {...props} />;
}

function JenniferCollectFieldsBody({ connection, value, onChange, saveNoteKey }: FieldsProps) {
  const idBase = useId();
  const mode = value.kind === "selection" ? value.selection.mode : "none";
  const domainsQ = useJenniferDomains(connection !== null && mode !== "none");
  const [drafts, setDrafts] = useState<Record<string, string>>({});
  const [openRows, setOpenRows] = useState<ReadonlySet<number>>(new Set());
  const lastIds = useRef<number[]>(
    value.kind === "selection" && value.selection.mode === "selected"
      ? value.selection.domainIds
      : [],
  );

  const root = useRef<HTMLDivElement>(null);
  const focusModeAfterRemove = useRef(false);
  const isSelection = value.kind === "selection";
  useEffect(() => {
    if (!focusModeAfterRemove.current || !isSelection) return;
    focusModeAfterRemove.current = false;
    const radios = root.current?.querySelectorAll<HTMLElement>('[role="radio"]');
    const target = Array.from(radios ?? []).find((r) => r.getAttribute("aria-checked") === "true");
    (target ?? radios?.[0])?.focus();
  }, [isSelection]);

  if (value.kind === "orphan") {
    return (
      <Callout variant="warn">
        {ko.jennifer.orphan}{" "}
        <button
          type="button"
          className={LINK}
          onClick={() => {
            focusModeAfterRemove.current = connection !== null;
            lastIds.current = [];
            setDrafts({});
            setOpenRows(new Set());
            onChange(NONE_VALUE);
          }}
        >
          {ko.jennifer.orphanRemove}
        </button>
      </Callout>
    );
  }
  if (connection === null && mode === "none") return null;

  const { selection, baselineEdits, invalidText = {} } = value;
  const ids = selection.mode === "selected" ? selection.domainIds : [];
  const domains = domainsQ.data;
  const effective = (id: number): Baseline =>
    baselineEdits[String(id)] ?? connection?.baselines[String(id)] ?? {};

  /** 적은 글자는 그 칸이 아직 NaN으로 남아 있을 때만 둔다. */
  const emit = (
    selectionNext: JenniferSelection,
    edits: Baselines,
    invalid: Record<string, string> = invalidText,
  ) => {
    const kept = Object.fromEntries(
      Object.entries(invalid).filter(([k]) => {
        const [id, key] = k.split(":");
        return Number.isNaN(edits[id]?.[key as BaselineField]);
      }),
    );
    onChange({
      kind: "selection",
      selection: selectionNext,
      baselineEdits: edits,
      ...(Object.keys(kept).length > 0 ? { invalidText: kept } : {}),
    });
  };

  const pruneEdits = (edits: Baselines, keep: (id: number) => boolean): Baselines =>
    Object.fromEntries(Object.entries(edits).filter(([k]) => keep(Number(k))));

  const forgetRows = (keep: (id: number) => boolean) => {
    setDrafts((d) =>
      Object.fromEntries(Object.entries(d).filter(([k]) => keep(Number(k.split(":")[0])))),
    );
    setOpenRows((s) => new Set([...s].filter(keep)));
  };

  const changeMode = (m: JenniferSelection["mode"]) => {
    if (m === "none") {
      forgetRows(() => false);
      emit({ mode: "none" }, {});
    } else if (m === "all") {
      emit({ mode: "all" }, baselineEdits);
    } else {
      const next = lastIds.current;
      forgetRows((id) => next.includes(id));
      emit(
        { mode: "selected", domainIds: next },
        pruneEdits(baselineEdits, (id) => next.includes(id)),
      );
    }
  };

  const forgetRow = (id: number) => forgetRows((x) => x !== id);

  const toggleDomain = (id: number) => {
    const has = ids.includes(id);
    const next = has ? ids.filter((x) => x !== id) : [...ids, id];
    lastIds.current = next;
    if (has) forgetRow(id);
    emit(
      { mode: "selected", domainIds: next },
      has ? pruneEdits(baselineEdits, (x) => x !== id) : baselineEdits,
    );
  };

  const toggleRow = (id: number) =>
    setOpenRows((s) => {
      const next = new Set(s);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  const fieldText = (id: number, key: BaselineField): string =>
    drafts[fieldKey(id, key)] ?? invalidText[fieldKey(id, key)] ?? textOf(effective(id)[key]);

  const editField = (id: number, key: BaselineField, text: string) => {
    setDrafts((d) => ({ ...d, [fieldKey(id, key)]: text }));
    const entry: Baseline = {};
    const invalid = { ...invalidText };
    for (const f of FIELDS) {
      const t = f.key === key ? text : fieldText(id, f.key);
      const parsed = parseBaselineText(t);
      if (parsed !== undefined) entry[f.key] = parsed;
      if (Number.isNaN(parsed)) invalid[fieldKey(id, f.key)] = t;
      else delete invalid[fieldKey(id, f.key)];
    }
    const original = connection?.baselines[String(id)] ?? {};
    const rest = { ...baselineEdits };
    delete rest[String(id)];
    emit(
      selection,
      sameBaseline(entry, original) ? rest : { ...rest, [String(id)]: entry },
      invalid,
    );
  };

  const listed = domains?.map((d) => d.domain_id) ?? [];
  const unlisted = ids.filter((id) => !listed.includes(id));
  const listFailed = domains === undefined && domainsQ.isError;
  const showList = mode !== "none" && (domains !== undefined || (listFailed && ids.length > 0));
  const showCount = mode === "selected" && (domains !== undefined || listFailed);
  const savedPart = (id: number): Baseline =>
    Object.fromEntries(
      Object.entries(effective(id)).filter(([, v]) => Number.isFinite(v)),
    ) as Baseline;
  const missing = ids.filter((id) => baselineSummary(savedPart(id)) === null).length;
  const podTotal = domains?.reduce((sum, d) => sum + d.instances_total, 0) ?? 0;
  const selectionErrors = jenniferErrors(value).filter((e) => e !== ko.jennifer.baselineRange);
  const saveNote =
    saveNoteKey === "run" ? ko.jennifer.baselineSaveOnRun : ko.jennifer.baselineSaveOnSchedule;

  const renderSummary = (id: number) => {
    const parts = baselineSummaryParts(savedPart(id));
    if (parts === null) return <span className="text-slate-400">{ko.jennifer.baselineNone}</span>;
    return (
      <span data-testid={`baseline-summary-${id}`} className="leading-[18px]">
        {parts.map((p, i) => (
          <Fragment key={p.label}>
            {i > 0 && " · "}
            <span className="text-slate-500">{p.label}</span> {p.value}
          </Fragment>
        ))}{" "}
        <span className="text-slate-500">{ko.jennifer.summarySuffix}</span>
      </span>
    );
  };

  const renderRow = (id: number, name: string, pods: number | null) => {
    const checked = selection.mode === "all" || ids.includes(id);
    const open = openRows.has(id);
    const edit = baselineEdits[String(id)];
    const formId = `${idBase}-form-${id}`;
    const summaryNone = baselineSummary(savedPart(id)) === null;
    const buttonLabel = summaryNone ? ko.jennifer.baselineAdd : ko.jennifer.baselineEdit;
    return (
      <li
        key={id}
        className="flex flex-col gap-1.5 border-b border-slate-100 px-2.5 py-1.5 last:border-b-0"
      >
        <div className="flex min-w-0 items-center gap-2">
          <label className="flex min-w-0 flex-1 cursor-pointer items-center gap-2">
            <input
              type="checkbox"
              checked={checked}
              disabled={selection.mode === "all"}
              onChange={() => toggleDomain(id)}
            />
            <span className="min-w-0 truncate text-[13.5px] text-slate-800" title={name}>
              {name}
            </span>
          </label>
          {pods !== null && (
            <span className="whitespace-nowrap text-xs leading-[18px] tabular-nums text-slate-500">
              {ko.jennifer.pods(pods)}
            </span>
          )}
        </div>
        {checked && (
          <>
            <div className="flex flex-wrap items-center gap-x-3 gap-y-1 pl-6 text-xs leading-[18px] tabular-nums text-slate-700">
              {renderSummary(id)}
              <button
                type="button"
                className={LINK}
                aria-label={ko.jennifer.baselineButtonAria(buttonLabel, name)}
                aria-expanded={open}
                aria-controls={open ? formId : undefined}
                onClick={() => toggleRow(id)}
              >
                {buttonLabel}
              </button>
            </div>
            {open && (
              <div
                id={formId}
                className="grid gap-x-2.5 gap-y-1.5 pb-1 pl-6 pt-0.5"
                style={{ gridTemplateColumns: "repeat(auto-fit,minmax(min(100%,150px),1fr))" }}
              >
                {FIELDS.map((f) => (
                  <label key={f.key} className="flex min-w-0 flex-col gap-[3px]">
                    <span className="text-xs text-slate-500">{f.label}</span>
                    <Input
                      type="text"
                      inputMode="numeric"
                      placeholder={ko.jennifer.baselineBlank}
                      numeric
                      aria-label={`${f.label} ${name}`}
                      aria-invalid={
                        edit !== undefined && !baselineValueValid(edit[f.key]) ? true : undefined
                      }
                      value={fieldText(id, f.key)}
                      onChange={(e) => editField(id, f.key, e.target.value)}
                    />
                  </label>
                ))}
              </div>
            )}
            {edit !== undefined && entryInvalid(edit) && (
              <p role="alert" className="pl-6 text-xs text-red-600">
                {ko.jennifer.baselineRange}
              </p>
            )}
          </>
        )}
      </li>
    );
  };

  return (
    <div ref={root} className="flex flex-col gap-2.5">
      <Segmented<JenniferSelection["mode"]>
        ariaLabel={ko.jennifer.modeLabel}
        value={mode}
        onChange={changeMode}
        options={[
          { value: "none", label: ko.jennifer.modeNone },
          { value: "all", label: ko.jennifer.modeAll },
          { value: "selected", label: ko.jennifer.modeSelected },
        ]}
      />
      {mode === "none" && <p className={NOTE}>{ko.jennifer.noneNote}</p>}
      {mode === "all" && (
        <p className={NOTE}>
          {domains ? ko.jennifer.allNote(domains.length, podTotal) : ko.jennifer.allNoteNoList}
        </p>
      )}
      {showCount && (
        <p className={NOTE}>
          <span>
            {ko.jennifer.pickedCount(ids.length)}
            {missing > 0 ? ` · ${ko.jennifer.missingBaselines(missing)}` : ""}
          </span>
          {domains && (
            <>
              {" "}
              <button type="button" className={LINK} onClick={() => void domainsQ.refetch()}>
                {ko.jennifer.reload}
              </button>
            </>
          )}
        </p>
      )}
      {mode !== "none" && domainsQ.isError && (
        <>
          <Callout variant="error" role="alert">
            {ko.jennifer.listFailed((domainsQ.error as Error).message)}{" "}
            <button type="button" className={LINK} onClick={() => void domainsQ.refetch()}>
              {ko.jennifer.reloadShort}
            </button>
          </Callout>
          <p className="text-xs text-slate-500">{ko.jennifer.allWithoutList}</p>
        </>
      )}
      {mode !== "none" && domainsQ.isFetching && !domains && !domainsQ.isError && (
        <p role="status" className="text-xs text-slate-500">
          {ko.common.loading}
        </p>
      )}
      {showList && (
        <ul className="max-h-[300px] overflow-auto rounded-md border border-slate-200">
          {domains?.map((d) => renderRow(d.domain_id, d.name, d.instances_total))}
          {unlisted.map((id) =>
            renderRow(
              id,
              listFailed ? ko.jennifer.domainIdOnly(id) : ko.jennifer.unlistedDomain(id),
              null,
            ),
          )}
        </ul>
      )}
      {selectionErrors.map((e) => (
        <p key={e} role="alert" className="text-xs text-red-600">
          {e}
        </p>
      ))}
      {showList && (
        <p className={NOTE}>
          {ko.jennifer.baselineNote} {saveNote}
        </p>
      )}
    </div>
  );
}
