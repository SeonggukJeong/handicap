// 시나리오 YAML에서 요청을 보내는 단계를 읽고, 화면 표의 줄과 이름으로 짝짓는다(spec §3.3 「단계의 짝」).
// 화면 코드(ui/src/print/scenarioFacts.ts)를 불러 쓰지 않고 같은 모양을 따로 읽는다.
import { parse } from "yaml";

const isObj = (v) => typeof v === "object" && v !== null && !Array.isArray(v);
const str = (v) => (v === undefined || v === null ? "" : String(v));

function walk(arr, out) {
  if (!Array.isArray(arr)) return;
  for (const s of arr) {
    if (!isObj(s)) continue;
    if (s.type === "loop") {
      walk(s.do, out);
    } else if (s.type === "if") {
      walk(s.then, out);
      if (Array.isArray(s.elif)) for (const e of s.elif) if (isObj(e)) walk(e.then, out);
      walk(s.else, out);
    } else if (s.type === "parallel") {
      if (Array.isArray(s.branches)) for (const b of s.branches) if (isObj(b)) walk(b.steps, out);
    } else if (s.type === "mix") {
      if (Array.isArray(s.flows)) for (const f of s.flows) if (isObj(f)) walk(f.steps, out);
    } else if (isObj(s.request)) {
      const id = str(s.id);
      out.push({ id, name: str(s.name) || id });
    }
  }
}

/** 요청을 보내는 단계(반복·분기·동시 분기·흐름 안 포함)를 적힌 순서로. YAML을 못 읽으면 빈 목록. */
export function scenarioSteps(yamlText) {
  let root;
  try {
    root = parse(yamlText);
  } catch {
    return { main: [], setup: [] };
  }
  const main = [];
  const setup = [];
  if (isObj(root)) {
    if (isObj(root.setup)) walk(root.setup.steps, setup);
    walk(root.steps, main);
  }
  return { main, setup };
}

// 본 단계 표는 동그라미 숫자(①–⑳)나 `21.`, 준비 스텝 표는 `1 ` 꼴, 속도 구간 표는 그 앞에 `✕ `가 더 붙을 수 있다.
const PREFIX = /^(?:✕\s+)?(?:[①-⑳]\s*|\d+\.?\s+)/u;

/** 화면 줄 이름에서 번호 글자를 뗀 것. */
export function stripNo(name) {
  return name.replace(PREFIX, "");
}

/** 줄 이름 = 단계 이름으로 짝짓는다. 같은 이름은 줄 순서대로. 리포트에만 있는 id는 이름 = id인 단계로 본다. */
export function pairRows(rows, refs, reportIds) {
  const known = new Set(refs.map((r) => r.id));
  const all = [...refs];
  for (const id of reportIds) {
    if (!known.has(id)) {
      known.add(id);
      all.push({ id, name: id });
    }
  }
  const used = new Set();
  const pairs = [];
  const unpaired = [];
  rows.forEach((row, i) => {
    const want = stripNo(row.name);
    const hit = all.findIndex((r, j) => !used.has(j) && r.name === want);
    if (hit < 0) {
      unpaired.push(i);
      return;
    }
    used.add(hit);
    pairs.push({ row: i, id: all[hit].id });
  });
  return { pairs, unpaired };
}
