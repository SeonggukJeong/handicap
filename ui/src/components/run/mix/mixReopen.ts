// 저장한 요청별 목표를 바뀐 시나리오에 맞추고, 바꾼 것마다 한 줄씩 알린다(spec R8).
import { josa } from "../../../i18n/josa";
import { ko } from "../../../i18n/ko";
import { addressKey } from "./mixAddress";
import {
  cellOf,
  cutUrl,
  freshKeys,
  pointLabel,
  pointRates,
  pointUnread,
  splitStoredUrl,
  stepUrl,
  stepsRowKey,
  visibleText,
  type MixDraft,
  type MixRowDraft,
} from "./mixDraft";
import type { MixStepInfo, MixTable } from "./mixTable";

type StepRef = { id: string; url: string };
/** `from` = 값을 가져올 옛 줄 번호. null이면 모든 시점이 0인 새 줄. */
type Draft = { row: MixRowDraft; from: number | null };

/** 저장된 줄 주소와 지금 주소를 견준다. 바뀌었으면 `?` 앞도 달라졌는지 함께 낸다. */
function compare(stored: string, info: MixStepInfo) {
  const { method, address } = splitStoredUrl(stored);
  const now = method === null ? cutUrl(info.url) : stepUrl(info);
  if (stored === now) return { changed: false, moved: false };
  const before = addressKey(method ?? info.method, address).base;
  const after = addressKey(info.method, splitStoredUrl(stepUrl(info)).address).base;
  return { changed: true, moved: before !== after };
}

const amount = (v: number): string =>
  Number(cellOf(v).text).toLocaleString("ko-KR", { maximumFractionDigits: 20 });

/** 이 줄의 초당 횟수를 이 시점에서 읽을 수 있는가. */
function readable(d: MixDraft, i: number, row: number): boolean {
  const share = d.entry === "share" && d.rows[row].kind === "steps";
  return share ? !pointUnread(d, i) : d.points[i].cells[row].value !== null;
}

/** 「목표는 (최고) 초당 n번(시작)이었습니다」 — 비율로 적었어도 초당 횟수로. 읽히는 시점이 없으면 null. */
function wasText(d: MixDraft, row: number): string | null {
  const rates = d.points.flatMap((_, i) => (readable(d, i, row) ? [pointRates(d, i)[row]] : []));
  if (rates.length === 0) return null;
  const peak = Math.max(...rates);
  const same = rates.every((r) => r === peak);
  const starts = d.rows[row].kind !== "steps";
  const say = starts
    ? same
      ? ko.mixRun.noticeWasStarts
      : ko.mixRun.noticeWasStartsPeak
    : same
      ? ko.mixRun.noticeWas
      : ko.mixRun.noticeWasPeak;
  return say(amount(peak));
}

const sentence = (...parts: (string | null)[]): string => parts.filter(Boolean).join(" ");

/** 뺀 요청 줄만큼 전체 RPS를 줄여 남은 요청의 초당 횟수를 그대로 둔다. 비율 칸은 적은 그대로. */
function cutTotals(d: MixDraft, kept: ReadonlySet<number>) {
  let cut = false;
  /** 줄여야 했지만 읽지 못한 값 때문에 줄이지 못한 시점. */
  const uncut: number[] = [];
  const points = d.points.map((p, i) => {
    if (pointUnread(d, i)) {
      const owed = d.rows.some(
        (row, k) => row.kind === "steps" && !kept.has(k) && p.cells[k].value !== 0,
      );
      if (owed) uncut.push(i);
      return p;
    }
    const rates = pointRates(d, i);
    let left = 0;
    let gone = 0;
    d.rows.forEach((row, k) => {
      if (row.kind !== "steps") return;
      if (kept.has(k)) left += rates[k];
      else gone += rates[k];
    });
    if (gone <= 0) return p;
    cut = true;
    return { ...p, total: cellOf(left) };
  });
  return { points, cut, uncut };
}

function totalNotices(d: MixDraft, cut: boolean, uncut: number[]): string[] {
  if (uncut.length === 0) return cut ? [ko.mixRun.noticeShareTotalCut] : [];
  const shown = uncut.slice(0, 3).map((i) => `「${pointLabel(d, i)}」`);
  const rest = uncut.length > 3 ? ` 외 ${uncut.length - 3}개` : "";
  // 시점이 하나뿐이면 부를 이름이 없다.
  const names = d.points.length === 1 ? null : `${shown.join(", ")}${rest}`;
  const left = ko.mixRun.noticeShareTotalUncut(names);
  return cut ? [left, ko.mixRun.noticeShareTotalCutRest] : [left];
}

export function reopenMix(d: MixDraft, t: MixTable): { draft: MixDraft; notices: string[] } {
  const info = new Map(t.steps.map((s) => [s.id, s]));
  const countable = (id: string) => {
    const s = info.get(id);
    return s !== undefined && s.counts !== null ? s : undefined;
  };
  const addresses = new Map<MixStepInfo, ReturnType<typeof addressKey>>();
  const addressOf = (s: MixStepInfo) => {
    let address = addresses.get(s);
    if (address === undefined) {
      address = addressKey(s.method, s.url);
      addresses.set(s, address);
    }
    return address;
  };
  const added: string[] = [];
  const moved: string[] = [];
  const removed: string[] = [];
  const rows: Draft[] = [];
  const detached: Draft[] = [];
  let changed = false;

  d.rows.forEach((row, from) => {
    if (row.kind === "flow") {
      const flow = t.flows.find((f) => f.name === row.flow);
      if (flow?.needsFlowRow) rows.push({ row, from });
      else {
        const why = flow === undefined ? ko.mixRun.noticeFlowGone : ko.mixRun.noticeFlowCountable;
        removed.push(sentence(why(visibleText(row.flow)), wasText(d, from)));
        changed = true;
      }
      return;
    }
    if (row.kind === "start") {
      if (t.needsStartRow && t.steps.length > 0) rows.push({ row, from });
      else {
        removed.push(sentence(ko.mixRun.noticeStartGone, wasText(d, from)));
        changed = true;
      }
      return;
    }
    if (row.steps.length === 0) {
      removed.push(sentence(ko.mixRun.noticeEmptyRow, wasText(d, from)));
      changed = true;
      return;
    }

    const kept: { step: StepRef; now: MixStepInfo; changed: boolean; moved: boolean }[] = [];
    const gone: string[] = [];
    for (const step of row.steps) {
      const now = countable(step.id);
      if (now !== undefined) {
        kept.push({ step, now, ...compare(step.url, now) });
        continue;
      }
      changed = true;
      const found = info.get(step.id);
      if (found === undefined) {
        const url = visibleText(step.url);
        const particle = josa(url, "이/가");
        // 주소로 부를 때 끝이 영문이면 「(이)가」가 되므로 「가」로 적는다.
        gone.push(ko.mixRun.noticeGone(url, particle === "(이)가" ? "가" : particle));
      } else {
        const say =
          found.uncounted === "never" ? ko.mixRun.noticeNever : ko.mixRun.noticeConditional;
        gone.push(say(visibleText(found.name)));
      }
    }

    // 합친 줄에 남을 주소: 그대로인 스텝들의 것. 모두 바뀌었으면 가장 많은 쪽.
    const still = kept.filter((k) => !k.moved);
    let bases = new Set(still.map((k) => addressOf(k.now).base));
    if (still.length === 0 && kept.length > 0) {
      const count = new Map<string, number>();
      for (const k of kept) {
        const base = addressOf(k.now).base;
        count.set(base, (count.get(base) ?? 0) + 1);
      }
      const most = [...count].reduce((a, b) => (b[1] > a[1] ? b : a));
      bases = new Set([most[0]]);
    }

    const stay: StepRef[] = [];
    const apart = new Map<string, StepRef[]>();
    for (const k of kept) {
      const url = k.changed ? stepUrl(k.now) : k.step.url;
      const next = { id: k.step.id, url };
      const leaves = k.moved && !bases.has(addressOf(k.now).base);
      if (leaves) {
        const key = addressOf(k.now).full;
        const group = apart.get(key);
        if (group === undefined) apart.set(key, [next]);
        else group.push(next);
      } else stay.push(next);
      if (k.changed) {
        changed = true;
        const say = leaves ? ko.mixRun.noticeDetached : ko.mixRun.noticeAddress;
        moved.push(say(visibleText(k.now.name), visibleText(k.step.url), visibleText(url)));
      }
    }
    for (const steps of apart.values()) {
      detached.push({ row: { key: stepsRowKey(steps), kind: "steps", steps }, from: null });
    }

    if (stay.length === 0) {
      // 줄의 목표는 마지막 알림에 한 번만 붙인다.
      gone.forEach((text, i) =>
        removed.push(i === gone.length - 1 ? sentence(text, wasText(d, from)) : text),
      );
      return;
    }
    const name = visibleText(info.get(stay[0].id)?.name ?? stay[0].url);
    for (const text of gone) removed.push(`${text} ${ko.mixRun.noticeRowKept(name)}`);
    rows.push({ row: { ...row, steps: stay }, from });
  });

  // 새로 셀 수 있게 된 스텝: 같은 주소의 줄에 넣거나 0인 새 줄.
  const used = new Set(
    [...rows, ...detached].flatMap(({ row }) =>
      row.kind === "steps" ? row.steps.map((s) => s.id) : [],
    ),
  );
  const fresh: Draft[] = [];
  /** 주소마다 그 주소의 스텝이 있는 첫 줄과 그 줄의 첫 스텝. */
  const homes = new Map<string, { at: Draft; first: StepRef }>();
  for (const at of [...rows, ...detached]) {
    if (at.row.kind !== "steps") continue;
    for (const s of at.row.steps) {
      const known = info.get(s.id);
      if (known === undefined) continue;
      const full = addressOf(known).full;
      if (!homes.has(full)) homes.set(full, { at, first: at.row.steps[0] });
    }
  }
  /** 줄마다 넣을 스텝, 시나리오 차례. */
  const joins = new Map<Draft, StepRef[]>();
  for (const step of t.steps) {
    if (step.counts === null || used.has(step.id)) continue;
    changed = true;
    const full = addressOf(step).full;
    const ref = { id: step.id, url: stepUrl(step) };
    const home = homes.get(full);
    if (home !== undefined) {
      const first = info.get(home.first.id)?.name ?? home.first.url;
      added.push(ko.mixRun.noticeJoined(visibleText(step.name), visibleText(first)));
      const joined = joins.get(home.at);
      if (joined === undefined) joins.set(home.at, [ref]);
      else joined.push(ref);
    } else {
      added.push(ko.mixRun.noticeNew(visibleText(step.name)));
      const at: Draft = {
        row: { key: stepsRowKey([ref]), kind: "steps", steps: [ref], isNew: true },
        from: null,
      };
      fresh.push(at);
      homes.set(full, { at, first: ref });
    }
  }
  for (const [at, joined] of joins) {
    if (at.row.kind === "steps") at.row = { ...at.row, steps: [...at.row.steps, ...joined] };
  }
  const newFlows: Draft[] = [];
  for (const f of t.flows) {
    const name = f.name;
    if (!f.needsFlowRow || name === null) continue;
    if (rows.some(({ row }) => row.kind === "flow" && row.flow === name)) continue;
    changed = true;
    added.push(ko.mixRun.noticeFlowAdded(visibleText(name)));
    newFlows.push({ row: { key: `f:${name}`, kind: "flow", flow: name, isNew: true }, from: null });
  }
  if (t.needsStartRow && t.steps.length > 0 && !rows.some(({ row }) => row.kind === "start")) {
    changed = true;
    added.push(ko.mixRun.noticeStartAdded);
    newFlows.push({ row: { key: "start", kind: "start" }, from: null });
  }

  if (!changed) return { draft: d, notices: [] };

  // 새 요청 줄은 요청 줄 끝에(흐름·시작 줄 앞).
  const at = rows.reduce((last, x, i) => (x.row.kind === "steps" ? i + 1 : last), 0);
  const all = [...rows.slice(0, at), ...detached, ...fresh, ...rows.slice(at), ...newFlows];
  const key = freshKeys([]);
  const nextRows = all.map(({ row }): MixRowDraft => ({ ...row, key: key(row.key) }));

  const requests = nextRows.some((r) => r.kind === "steps");
  const entry = requests ? d.entry : "rate";
  const totals =
    entry === "share"
      ? cutTotals(d, new Set(rows.flatMap(({ from }) => (from === null ? [] : [from]))))
      : { points: d.points, cut: false, uncut: [] };
  removed.push(...totalNotices(d, totals.cut, totals.uncut));

  const points = totals.points.map((p) => ({
    ...p,
    cells: all.map(({ from }) => (from === null ? cellOf(0) : p.cells[from])),
  }));
  return {
    draft: { ...d, entry, rows: nextRows, points },
    notices: [...added, ...moved, ...removed],
  };
}
