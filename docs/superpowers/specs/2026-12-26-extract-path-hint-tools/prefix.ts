import { readFileSync } from "node:fs"; import { checkPath } from "./rules.ts";
let n = 0, prefixes = 0; const bad: string[] = [];
for (const l of readFileSync("rows.jsonl", "utf8").trimEnd().split("\n")) { const [p, e] = JSON.parse(l); if (e !== "ok" && e !== "Unreadable") continue; if (e !== "ok") continue; n++;
  const cs = [...p]; if (cs.length > 400) continue; for (let k = 1; k < cs.length; k++) { prefixes++; const v = checkPath(cs.slice(0, k).join("")); if (v !== "ok" && v !== "Unreadable") bad.push(v + " " + cs.slice(0, k).join("") + "  <=  " + p); } }
console.log("되는 경로", n, "앞부분", prefixes, "앞부분이 거절됨", bad.length, bad.slice(0, 5));
