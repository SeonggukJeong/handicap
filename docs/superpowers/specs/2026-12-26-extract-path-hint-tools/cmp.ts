import { readFileSync } from "node:fs"; import { checkPath } from "./rules.ts";
const rows = readFileSync(process.argv[2], "utf8").trimEnd().split("\n").map((l) => JSON.parse(l) as [string, string]);
for (const strict of [false, true]) {
  const m = new Map<string, string[]>(); let regexOnly = 0; const seen = new Map<string, number>();
  for (const [p, e] of rows) { const g = checkPath(p, strict); seen.set(e, (seen.get(e) ?? 0) + 1); if (e === "BadRegex" && g === "ok") { regexOnly++; continue; } if (g !== e) { const k = `engine=${e} ui=${g}`; (m.get(k) ?? m.set(k, []).get(k)!).push(p); } }
  console.log(strict ? "규칙 더한 판" : "그대로 옮긴 판", rows.length, "정규식만", regexOnly);
  if (strict) console.log(Object.fromEntries(seen));
  for (const [k, v] of m) console.log("  ", k, v.length, JSON.stringify(v.sort((a, b) => a.length - b.length).slice(0, 5)));
}
const long = "$" + "[?(".repeat(5) + "@.a==1 && ".repeat(90); let t = performance.now(); for (let k = 0; k < 1000; k++) checkPath(long.slice(0, 1000)); console.log("1000자 한 번(ms)", ((performance.now() - t) / 1000).toFixed(4));
