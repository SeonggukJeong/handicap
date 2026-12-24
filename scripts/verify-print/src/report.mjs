// 인쇄 맞대기 보고서: 결과(RunResult[])를 요약·HTML·JSON으로 옮긴다.
// 대상에서 온 글자(where·shown·expected·묶음 이름·시험 id·덧말)는 모두 clip → esc를 거쳐 싣는다.

const CLIP = 64;
const BAD_CAP = 20;

export function clip(text) {
  const cs = [...String(text)];
  return cs.length > CLIP ? cs.slice(0, CLIP).join("") + "…" : cs.join("");
}

export function esc(text) {
  return String(text)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

/** 제어·서식 문자(U+202E 등)는 보이는 `\u{XXXX}` 글자로 바꾼다: 자르기 전에 해야 글자 수가 보이는 글자와 맞는다. */
export function visible(text) {
  return String(text).replace(/[\p{Cc}\p{Cf}]/gu, (c) => `\\u{${c.codePointAt(0).toString(16).toUpperCase()}}`);
}

const safe = (text) => esc(clip(visible(text)));

/** 묶음 수: 맞대지 못한 run·화면(범위 밖으로 둔 화면 포함)·기다린 갈래는 칸 0개짜리 어긋난 묶음 하나로 센다. */
export function summarize(runs, waited) {
  let bundles = waited.length;
  let matched = 0;
  let cells = 0;
  let clean = true;
  for (const r of runs) {
    if (r.note) {
      clean = false;
      bundles += 1;
    }
    for (const s of r.screens) {
      if (!s.opened) {
        clean = false;
        bundles += 1;
      }
      for (const b of s.bundles) {
        bundles += 1;
        cells += b.cells;
        if (b.bad.length === 0 && b.cells >= 1) matched += 1;
        else clean = false;
      }
    }
  }
  const pass = clean && waited.length === 0 && cells >= 1 && matched === bundles;
  return { bundles, matched, cells, pass };
}

export function terminalLine(sum) {
  return `인쇄 숫자: ${sum.matched} / ${sum.bundles} 묶음 일치(칸 ${sum.cells}개)`;
}

const KIND = { standard: "표준판", summary: "요약판" };
const BASIS = { steady: "유지 구간 기준", whole: "run 전체 기준" };

const HOW = { reversed: "쌍을 거꾸로 줌", default: "쌍을 주지 않음", baseline: "기준 run을 줌" };

const plain = (text) => clip(visible(text));

function screenTitle(s) {
  const base = KIND[s.kind] ?? clip(s.kind);
  if (s.pair) {
    const how = HOW[s.how] === undefined ? "" : ` · ${HOW[s.how]}`;
    return `이전 ${plain(s.pair.before)} → 이후 ${plain(s.pair.after)} · ${base}${how}`;
  }
  return s.basis && BASIS[s.basis] ? `${base} · ${BASIS[s.basis]}` : base;
}

const bundleMatch = (b) => b.bad.length === 0 && b.cells >= 1;

const CONFIRMED = [
  "인쇄 화면(표준판·요약판)에 찍힌 숫자 글자가 같은 run의 리포트 값에서 만든 기대 글자와 같은지 칸마다 맞댔다.",
  "합격 기준을 건 run의 판정 상자·지표 칸의 목표 줄·그 밖의 기준 표·부록 표·속도 구간의 판정 쌍 칸을 리포트의 판정 줄에서 만든 기대 글자와 맞댔다. 요약 문장은 꼴을 알아본 문장의 판정·오류 몫·건수·응답 시간 숫자를 리포트 값과 맞댔다(보지 않는 문장과 수는 아래).",
  "비교 인쇄 화면(쌍마다 표준판·요약판)의 머리의 이전·이후 id와 판정 낱말, 종합 상자의 개수·결론·판정이 바뀐 줄, 요약 문장 속 숫자, 핵심 지표 표·단계별 95%·평균 응답 시간 표·단계별 오류 표·속도 구간 비교 표의 이전·이후 값과 변화를 두 run의 리포트에서 따로 계산한 기대 글자와 칸마다 맞댔다. 이전·이후가 뒤바뀐 화면은 표마다 불일치로 잡는다. 합격 기준이 같은 쌍에서는 단계별 응답 시간 표의 「기준 안으로」·「기준 초과」 글자도 두 run의 값과 상한으로 맞댄다.",
  "묶음의 판정은 어긋난 칸이 없고 맞댄 칸이 1개 이상일 때만 일치다.",
];

const CANNOT = [
  "비교 인쇄: 조건 카드·측정 조건 대조 표·요약 문장 4번 줄의 글자 — run 설정을 옮겨 적고 견준 것이다. 종합 상자가 참고용인지도 화면에서 읽는다.",
  "비교 인쇄: 「남은 문제」 목록과 오류 표의 「남은 문제」 작은 글자.",
  "비교 인쇄: 그림 — 덤벨의 점·화살표·눈금·기준 선, 핵심 지표의 막대, 겹쳐 보기(처리량·오류·평균 응답 시간) 그림과 그 읽는 법 글, 속도 구간 막대.",
  "비교 인쇄: 오류로 센 코드의 분류에 기대는 것 — 간단하지 않은 쌍(상태 코드 검사가 있는 시나리오·규칙 번호가 2가 아닌 run)의 오류율 줄 분류·오류 표·코드 문장, 별표(*)와 그 각주, 「응답 받은 뒤 실패」 칸.",
  "비교 인쇄: 요청 0건인 run이 낀 비교(「비교 불가」), 중단·실패한 run이 낀 비교, 계단 부하 run이 낀 비교.",
  "비교 인쇄: run 넷 이상에서 쌍 고르기, run 둘에 baseline을 준 화면(쌍이 달라지지 않는다).",
  "비교 인쇄: 요약판이 몇 단계로 줄었는지 — 「한눈에 보기」 칸이 없는 요약판에서 요약 문장 2·3·5번 줄이 모두 빠져도 되는 판(3단계 이상)인지는 가리지 못한다.",
  "비교 인쇄: 머리의 측정 기간·라벨·시나리오 이름·작성일, 쪽 아래 글, 쪽 번호.",
  "계단 부하 run의 인쇄 — 검증 시험에 계단 run이 없다.",
  "요청별 목표로 돈 run의 「요청별 목표와 실제」 절(문장·표·그림·까닭) — 검증 시험에 그런 run이 없다.",
  "그림(시간에 따른 변화·응답 시간·부록의 단계별 그림)의 축 눈금·점·막대.",
  "측정 조건(부하 조건·기간·제한 시간)·대상 시스템·측정 일시 — run 설정을 옮겨 적은 것이다.",
  "오류로 센 코드의 분류에 기대는 것 — 단계별 결과 표의 「그 밖」 칸과 칸의 색·표지, 상태 낱말(정상·오류 있음·느림), 문제 단계 문장 전체, 요약 문장이 고른 단계·코드가 「가장 큰 것」인지, 느린 단계 문장의 「 외 N개」, 문장이 말하는 시각, 요약판이 어느 단계를 골라 보이는지.",
  "요약 문장 가운데 화면이 어느 꼴의 문장을 골랐는지 — 못 지킨 기준이 있는데 판정 문장이 화면에 없어도 지나간다(보이는 문장만 본다).",
  "이름이 같은 단계가 둘 이상이면 문장이 그 가운데 어느 단계를 말하는지 — 같은 이름의 어느 한 단계와 수가 맞으면 일치로 본다.",
  "속도 구간 표 아래의 풀이 줄·각주, 표의 ▲·✕ 기호, 용어 풀이, 쪽 번호.",
  "표본을 「모든 요청」·「실패한 요청」으로 바꾼 인쇄 — 인쇄 화면은 표본 인자를 읽지 않는다.",
  "종이에 실제로 찍힌 모양(쪽 나눔·잘림) — 화면의 글자를 읽는다. PDF를 만들지 않는다.",
  "요청 0건·중단·실패한 run의 인쇄.",
  "이 판의 run이 밟지 않은 표시 갈래 — 아래 「이 판에서 나오지 않은 갈래」에 이름을 적는다.",
];

const STYLE = `  :root { --ink:#1f2430; --sub:#5b6474; --line:#d9dee7; --card:#fff;
          --ok:#1a7f4b; --okbg:#e7f5ec; --bad:#b42318; --badbg:#fdecea; }
  * { box-sizing: border-box; }
  body { margin:0; background:#fff; color:var(--ink);
         font: 14px/1.55 -apple-system, "Segoe UI", "Malgun Gothic", "Apple SD Gothic Neo", sans-serif; }
  .sheet { max-width:980px; margin:24px auto; padding:0 20px; overflow-wrap:anywhere; }
  h2 { font-size:20px; margin:0 0 4px; }
  h3 { font-size:15px; margin:28px 0 8px; padding-bottom:6px; border-bottom:2px solid var(--ink); }
  h4 { font-size:14px; margin:16px 0 6px; }
  .meta { color:var(--sub); font-size:13px; }
  .verdict { margin:18px 0; padding:14px 18px; border-radius:8px; background:var(--okbg); border:1px solid #b7e0c6; }
  .verdict.bad { background:var(--badbg); border-color:var(--bad); }
  .verdict .big { font-size:22px; font-weight:700; color:var(--ok); }
  .verdict.bad .big { color:var(--bad); }
  .verdict .txt { font-size:13.5px; margin-top:4px; }
  .boxes { display:flex; flex-wrap:wrap; gap:12px; }
  .box { flex:1 1 300px; min-width:0; padding:10px 14px; border:1px solid var(--line); border-radius:8px; }
  .box.confirmed { background:var(--okbg); border-color:#b7e0c6; }
  .box.cannot { background:#fafbfd; }
  .box h4 { margin:0 0 6px; }
  ul.plain { margin:4px 0 0; padding-left:18px; } ul.plain li { margin:3px 0; font-size:13px; }
  table { width:100%; border-collapse:collapse; table-layout:fixed; font-variant-numeric: tabular-nums; }
  th, td { padding:5px 8px; border-bottom:1px solid var(--line); text-align:right; overflow-wrap:anywhere; }
  th { font-size:12.5px; color:var(--sub); font-weight:600; background:#fafbfd; }
  th:first-child, td:first-child { text-align:left; }
  col.c-name { width:56%; } col.c-cells { width:22%; } col.c-verdict { width:22%; }
  .ok { color:var(--ok); font-weight:600; } .bad { color:var(--bad); font-weight:700; }
  tr.fail td { background:var(--badbg); border-bottom:0; }
  tr.detail td { background:var(--badbg); text-align:left; padding:0 8px 8px; }
  table.d { margin:0; }
  table.d th, table.d td { text-align:left; font-size:12.5px; background:transparent; }
  col.d-where { width:34%; } col.d-shown { width:33%; } col.d-exp { width:33%; }
  .rest { font-size:12.5px; margin:6px 0 0; font-weight:600; }
  .note { font-size:12.5px; color:var(--sub); margin:4px 0; }
  @page { size:A4 portrait; margin:12mm; }
  @media print {
    .sheet { margin:0; padding:0; max-width:none; }
    table { font-size:11px; }
    th, td { padding:4px 6px; }
    tr, .verdict, .box { break-inside:avoid; }
    h3, h4 { break-after:avoid; }
  }`;

function badDetail(b) {
  const shownBad = b.bad.slice(0, BAD_CAP);
  const rows = shownBad
    .map((x) => `<tr><td>${safe(x.where)}</td><td>${safe(x.shown)}</td><td>${safe(x.expected)}</td></tr>`)
    .join("");
  const rest = b.bad.length - shownBad.length;
  const restLine = rest > 0 ? `<div class="rest bad">보이지 않은 나머지 ${rest}칸</div>` : "";
  return (
    `<tr class="detail"><td colspan="3"><table class="d"><colgroup><col class="d-where"><col class="d-shown"><col class="d-exp"></colgroup>` +
    `<tr><th>줄·칸</th><th>찍힌 글자</th><th>기대 글자</th></tr>${rows}</table>${restLine}</td></tr>`
  );
}

function bundleRows(b) {
  const ok = bundleMatch(b);
  const chip = ok ? `<span class="ok">일치</span>` : `<span class="bad">불일치</span>`;
  const head = `<tr${ok ? "" : ' class="fail"'}><td>${safe(b.name)}</td><td>${Number(b.cells)}</td><td>${chip}</td></tr>`;
  if (ok) return head;
  if (b.bad.length === 0) {
    return head + `<tr class="detail"><td colspan="3"><div class="rest bad">맞댄 칸이 없다</div></td></tr>`;
  }
  return head + badDetail(b);
}

function screenBlock(s) {
  const title = `<h4>${esc(screenTitle(s))}</h4>`;
  if (!s.opened) return `${title}<p class="note bad">${s.note ? safe(s.note) : "화면을 열지 못했다."}</p>`;
  const rows = s.bundles.map(bundleRows).join("");
  return (
    `${title}<table><colgroup><col class="c-name"><col class="c-cells"><col class="c-verdict"></colgroup>` +
    `<tr><th>묶음</th><th>맞댄 칸</th><th>판정</th></tr>${rows}</table>`
  );
}

function runBlock(r, n) {
  const label = r.caseId ? safe(r.caseId) : "(시험 이름 없음)";
  const ids = Array.isArray(r.runIds) ? r.runIds.map(safe) : [];
  const id = r.runId ? ` · run ${safe(r.runId)}` : ids.length > 0 ? ` · run ${ids.join(" · ")}` : "";
  const head = `<h3>${n}. ${label}${id}</h3>`;
  const note = r.note ? `<p class="note bad">${safe(r.note)}</p>` : "";
  return head + note + r.screens.map(screenBlock).join("");
}

export function renderHtml({ runs, sum, measureLine, missing, waited, startedUtc, version }) {
  const verdictClass = sum.pass ? "verdict" : "verdict bad";
  const verdictText = sum.pass ? "모두 일치했다." : "일치하지 않은 곳이 있거나 확인하지 못한 곳이 있다.";
  const waitedLine =
    waited.length > 0
      ? `<div class="txt bad">기다렸는데 한 번도 맞대지 못한 갈래 ${waited.length}개: ${waited.map((w) => `「${safe(w)}」`).join(", ")}.</div>`
      : "";
  const measure = measureLine == null ? "" : `<div class="txt">${safe(measureLine)}</div>`;
  const missingBlock =
    missing.length > 0
      ? `<p class="note">${missing.length}개 — ${missing.map((m) => `「${safe(m)}」`).join(", ")}</p>`
      : `<p class="note">없다.</p>`;
  return `<!DOCTYPE html>
<html lang="ko">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Handicap 인쇄 숫자 맞대기 보고서</title>
<style>
${STYLE}
</style>
</head>
<body>
<div class="sheet">
  <h2>Handicap 인쇄 숫자 맞대기 보고서</h2>
  <div class="meta">Handicap ${safe(version)} · ${safe(startedUtc)}</div>
  <div class="${verdictClass}">
    <div class="big">${sum.matched} / ${sum.bundles} 묶음 일치(칸 ${sum.cells}개)</div>
    <div class="txt">${verdictText}</div>
    ${waitedLine}
    ${measure}
  </div>
  <div class="boxes">
    <div class="box confirmed"><h4>이 결과로 확인된 것</h4><ul class="plain">${CONFIRMED.map((t) => `<li>${esc(t)}</li>`).join("")}</ul></div>
    <div class="box cannot"><h4>이 결과만으로 판단할 수 없는 것</h4><ul class="plain">${CANNOT.map((t) => `<li>${esc(t)}</li>`).join("")}</ul></div>
  </div>
  <h3>이 판에서 나오지 않은 갈래</h3>
  ${missingBlock}
${runs.map((r, i) => runBlock(r, i + 1)).join("\n")}
</div>
</body>
</html>
`;
}

export function rawJson({ runs, sum, measureLine, missing, waited, startedUtc, version }) {
  return {
    version: clip(version),
    startedUtc: clip(startedUtc),
    measureLine: measureLine == null ? null : clip(measureLine),
    summary: { ...sum },
    waited: waited.map(clip),
    missing: missing.map(clip),
    runs: runs.map((r) => ({
      caseId: r.caseId == null ? null : clip(r.caseId),
      runId: r.runId == null ? null : clip(r.runId),
      ...(Array.isArray(r.runIds) ? { runIds: r.runIds.map(clip) } : {}),
      note: r.note == null ? null : clip(r.note),
      screens: r.screens.map((s) => ({
        kind: s.kind,
        basis: s.basis,
        ...(s.pair ? { pair: { before: clip(s.pair.before), after: clip(s.pair.after) }, how: clip(s.how) } : {}),
        opened: s.opened,
        note: s.note == null ? null : clip(s.note),
        bundles: s.bundles.map((b) => ({
          name: clip(b.name),
          cells: b.cells,
          match: bundleMatch(b),
          badCount: b.bad.length,
          bad: b.bad.slice(0, BAD_CAP).map((x) => ({ where: clip(x.where), shown: clip(x.shown), expected: clip(x.expected) })),
        })),
      })),
    })),
  };
}
