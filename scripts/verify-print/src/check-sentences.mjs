// 요약 문장 묶음(R25·R26): 「요약 (자동 작성)」 상자의 문장을 꼴로 알아보고 그 안의 숫자를 리포트와 맞댄다.
// 단계 이름은 문장에서 잘라 내지 않는다. 시나리오의 이름 목록(긴 이름부터)을 꼴에 넣어 보아 찾는다.
// 화면 글자와 기대 글자는 대상에서 온 글자 그대로 Bundle.bad에 싣는다(자르기·이스케이프는 보고서 쪽).
import { W } from "./words.mjs";
import { norm, fmtCount, fmtMs, criterionPair } from "./format.mjs";
import { rowName, stepLimit, notePair, baseDigits, isArbitraryPercentile } from "./criteria.mjs";
import { bundle, compare } from "./check-head.mjs";
import { tpl } from "./template.mjs";

const VERDICT_MARKS = [" 기준을 넘었습니다 (", " 기준에 못 미쳤습니다 (", " 기준을 지키지 못했습니다 ("];
const HIDDEN_FORMS = [W.sentHiddenUncounted, W.sentHiddenUncountedRule2, W.sentHiddenUnknown];

const ALL_MET = tpl(W.sentAllMet, ["\\d+"]);
const FALLBACK = tpl(W.sentFallback, [".+"]);

/** 시나리오의 본 단계 이름(공백 묶음을 한 칸으로 — 화면 문장을 다듬은 뒤 따옴표 안에 남는 꼴) → 그 이름의 id 목록(시나리오 순서). 긴 이름부터, 리포트에만 있는 id는 이름 = id. */
function nameList(steps, report) {
  const byName = new Map();
  const ids = new Set();
  const add = (name, id) => {
    const key = String(name).replace(/\s+/gu, " ");
    if (!byName.has(key)) byName.set(key, []);
    byName.get(key).push(id);
  };
  for (const s of steps.main) {
    ids.add(s.id);
    add(s.name, s.id);
  }
  for (const s of report.steps ?? []) {
    if (!ids.has(s.step_id)) {
      ids.add(s.step_id);
      add(s.step_id, s.step_id);
    }
  }
  return [...byName.entries()].sort((a, b) => b[0].length - a[0].length);
}

/** 같은 이름의 단계가 여럿이면 id마다 맞대어 보아, 어느 하나라도 어긋남이 없으면 그것을, 아니면 첫 id의 결과를 b에 합친다. */
function againstIds(b, ids, fn) {
  let first = null;
  for (const id of ids) {
    const trial = bundle(b.name);
    fn(trial, id);
    if (first === null) first = trial;
    if (trial.bad.length === 0) {
      first = trial;
      break;
    }
  }
  b.cells += first.cells;
  b.bad.push(...first.bad);
}

/** 이름을 긴 것부터 넣어 보아 처음 맞는 꼴. make(name) = 정규식 목록.
 *  꼴은 이름을 글자 그대로 품으므로 문장에 없는 이름은 정규식을 만들기 전에 건너뛴다. */
function matchNamed(text, names, make) {
  for (const [name, ids] of names) {
    if (!text.includes(name)) continue;
    for (const form of make(name)) {
      const m = (form.re ?? form).exec(text);
      if (m !== null) return { ids, m, form };
    }
  }
  return null;
}

const ELAPSED = ".+";

function identityForms(name) {
  const tails = [(e) => W.sentFirstSeen(e), (e) => W.sentContinuing(e), null];
  const out = [];
  const whats = [
    { fn: () => W.sentIdentityResidual, patterns: [] },
    { fn: () => W.sentIdentityNotSent, patterns: [] },
    { fn: (c) => W.sentIdentityMostly(c), patterns: [".+"] },
  ];
  for (const what of whats) {
    for (const tail of tails) {
      const patterns = ["\\d+", ...what.patterns, ...(tail === null ? [] : [ELAPSED])];
      const withCode = what.patterns.length === 1;
      const re = tpl((p, ...rest) => {
        const w = withCode ? what.fn(rest[0]) : what.fn();
        const t = tail === null ? "" : tail(rest[rest.length - 1]);
        return W.sentIdentityMain(p, name, w) + t;
      }, patterns);
      out.push({ re, withCode });
    }
  }
  return out;
}

function statCount(step, code) {
  return step?.status_counts?.[code] ?? 0;
}

/** 「대부분 <코드 글자>」의 코드가 그 단계 status_counts에 있는지 한 칸. 코드 글자에서 읽을 수 없으면 어긋난 칸. */
function checkCode(b, at, codeText, step) {
  b.cells += 1;
  const digits = /^\d{3}/.exec(codeText);
  let key = null;
  if (digits !== null) key = digits[0];
  else if (codeText.startsWith(W.sentNoneCodePrefix)) key = "0";
  if (key === null) {
    b.bad.push({ where: `${at} 코드`, shown: codeText, expected: "(세 자리 코드 또는 「응답 없음」으로 시작)" });
    return;
  }
  if (statCount(step, key) < 1) {
    b.bad.push({ where: `${at} 코드`, shown: codeText, expected: `(그 단계의 응답 코드에 ${key}가 1건 이상 있음)` });
  }
}

/** 요약 문장 묶음. criteria = run 설정의 profile.criteria(없으면 null). */
export function checkSentences(screen, report, steps, seen, criteria = null) {
  const b = bundle("요약 문장");
  const lines = screen.summary ?? [];
  if (lines.length === 0) {
    b.cells = 1;
    b.bad.push({ where: "문장 없음", shown: "(문장 없음)", expected: "요약 문장이 한 줄 이상 있음" });
    return b;
  }
  b.cells = 1; // 문장 꼴

  const names = nameList(steps, report);
  const stepName = (() => {
    const m = new Map([...steps.main, ...steps.setup].map((s) => [s.id, s.name]));
    return (id) => m.get(id) ?? id;
  })();
  const reportStep = (id) => (report.steps ?? []).find((s) => s.step_id === id);
  const errors = report.summary?.errors ?? 0;
  const share = (id) => {
    if (!(errors > 0)) return "(오류 0건 — 이 문장이 나올 수 없음)";
    const n = reportStep(id)?.error_count ?? 0;
    return String(Math.round(Math.min(1, n / errors) * 100));
  };

  lines.forEach((text, i) => {
    const at = `문장 ${i + 1}`;

    if (ALL_MET.test(text)) {
      // 화면은 판정이 있고 못 지킨 줄이 없을 때만 이 문장을 낸다(ui/src/print/verdict.ts verdictBox의 pass).
      const rows = report.verdict?.criteria ?? [];
      let wrong = null;
      if (!report.verdict) wrong = "판정 없음";
      else if (rows.some((r) => !r.passed)) wrong = "못 지킨 기준이 있음";
      if (wrong !== null) {
        b.cells += 1;
        b.bad.push({ where: `${at} 모두 지킴`, shown: text, expected: wrong });
        return;
      }
      seen.add("문장: 모두 지킴");
      compare(b, at, text, norm(W.sentAllMet(rows.length)));
      return;
    }

    if (VERDICT_MARKS.some((mark) => text.includes(mark))) {
      seen.add("문장: 넘음·모자람");
      const rows = report.verdict?.criteria ?? [];
      const missed = rows.filter((r) => !r.passed);
      if (missed.length === 0) {
        b.cells += 1;
        b.bad.push({ where: at, shown: text, expected: "(못 지킨 기준이 없음)" });
        return;
      }
      const row = missed[0];
      const subj = Object.hasOwn(W.criteriaSubj, row.metric)
        ? W.criteriaSubj[row.metric]
        : isArbitraryPercentile(row.metric)
          ? "이"
          : W.unknownSubj;
      const pair = criterionPair(row.metric, row.actual, row.threshold, row.capped ?? false);
      notePair(pair, baseDigits(row.metric), row, seen);
      const subject = rowName(row, stepName);
      let head;
      if (row.no_sample) head = W.sentVerdictNoSample(subject, subj, W.noSample, pair.threshold, row.direction);
      else {
        const act = pair.tiny ? `${pair.actual} ${W.tiny}` : pair.actual;
        head = row.direction === "max" ? W.sentVerdictOver(subject, subj, act, pair.threshold) : W.sentVerdictUnder(subject, subj, act, pair.threshold);
      }
      compare(b, at, text, norm(head + (missed.length > 1 ? W.sentMore(missed.length - 1) : "")));
      return;
    }

    // 문제 단계 문장은 읽지 않는다(맞댄 칸이 없으니 갈래로도 세지 않는다).
    if (text.startsWith(W.sentProblemHead)) return;

    const scattered = matchNamed(text, names, (name) => [tpl((p) => W.sentScattered(name, p), ["\\d+"])]);
    if (scattered !== null) {
      seen.add("문장: 오류 흩어짐");
      againstIds(b, scattered.ids, (t, id) => compare(t, `${at} 오류 몫`, scattered.m[1], share(id)));
      return;
    }

    const identity = matchNamed(text, names, identityForms);
    if (identity !== null) {
      seen.add("문장: 오류 몫");
      againstIds(b, identity.ids, (t, id) => {
        compare(t, `${at} 오류 몫`, identity.m[1], share(id));
        if (identity.form.withCode) checkCode(t, at, identity.m[2], reportStep(id));
      });
      return;
    }

    const hidden = matchNamed(text, names, (name) =>
      HIDDEN_FORMS.map((fn) => tpl((c, n) => fn(name, c, n), ["\\d{3}", "[\\d,]+"])),
    );
    if (hidden !== null) {
      seen.add("문장: 가려진 응답");
      const [, code, n] = hidden.m;
      againstIds(b, hidden.ids, (t, id) => compare(t, `${at} 건수`, n, fmtCount(statCount(reportStep(id), code))));
      return;
    }

    const slow = matchNamed(text, names, (name) => [
      tpl((a, t) => W.sentSlow(name, a, t), [".+?", ".+?"]),
      tpl((a, t, n) => W.sentSlow(name, a, t) + W.sentMore(n), [".+?", ".+?", "\\d+"]),
    ]);
    if (slow !== null) {
      seen.add("문장: 느린 단계");
      const [, actual, limitText] = slow.m;
      againstIds(b, slow.ids, (t, id) => {
        const limit = stepLimit(criteria, id, "p95_ms");
        if (limit === null) {
          t.cells += 1;
          t.bad.push({ where: `${at} 기준`, shown: limitText, expected: "(이 단계에 95% 응답 시간 기준이 없음)" });
          return;
        }
        const st = reportStep(id);
        const stats = st?.stats ?? null;
        const ms = stats ? stats.p95_us / 1000 : (st?.p95_ms ?? 0);
        const cut = stats ? stats.p95_us >= 60_000_000 : (st?.p95_ms ?? 0) >= 60000;
        const pair = criterionPair("p95_ms", ms, limit, cut);
        notePair(pair, baseDigits("p95_ms"), {}, seen);
        compare(t, `${at} 실측`, actual, norm(pair.tiny ? `${pair.actual} ${W.tiny}` : pair.actual));
        compare(t, `${at} 기준`, limitText, norm(pair.threshold));
      });
      return;
    }

    if (FALLBACK.test(text)) {
      // 화면은 다른 문장이 하나도 없을 때만 이 문장을 낸다(ui/src/print/sentences.ts summaryLines).
      // 오류가 있으면 오류 몫 문장이, 판정이 있으면 「모두 지켰습니다」나 넘음·모자람 문장이 나온다.
      let wrong = null;
      if (errors > 0) wrong = "오류가 있음";
      else if (report.verdict) wrong = "판정이 있음";
      if (wrong !== null) {
        b.cells += 1;
        b.bad.push({ where: `${at} 오류 없이 끝남`, shown: text, expected: wrong });
        return;
      }
      seen.add("문장: 오류 없이 끝남");
      compare(b, at, text, norm(W.sentFallback(fmtMs(report.summary?.p95_ms ?? 0))));
      return;
    }

    if (/\d/.test(text)) {
      b.cells += 1;
      b.bad.push({ where: `${at} 알 수 없는 문장`, shown: text, expected: "(알려진 꼴의 문장)" });
    }
  });
  return b;
}
