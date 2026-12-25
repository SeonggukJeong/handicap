export type Refusal = "TooLong"|"FilterDepth"|"ParenDepth"|"SecondDescend"|"DescendInFilter"|"SecondList"|"AfterList"|"LongList"|"RootInFilter"|"ManyCompares"|"RegexNotLiteral"|"ManyRegexes";
type Verdict = "ok" | "Unreadable" | Refusal;
class Stop { why: Verdict; constructor(w: Verdict) { this.why = w; } }
const stop = (w: Verdict): never => { throw new Stop(w); };
const INT = "(?:0|-?[1-9]\\d*)";
const INDEX = new RegExp(`^${INT}$`);
const SLICE = new RegExp(`^(?:${INT}[ \\t\\r\\n]*)?:[ \\t\\r\\n]*(?:${INT}[ \\t\\r\\n]*)?(?::[ \\t\\r\\n]*(?:${INT})?)?$`);
const NUMBER = /^-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][-+]?\d+)?$/;
type Op = { t: "lit"|"rel"|"root"; one: boolean } | { t: "fn"; value: boolean; one: boolean };
export function checkPath(path: string, strict = true): Verdict {
  const cs = [...path];
  if (cs.length > 1000) return "TooLong";
  let i = 0, filters = 0, parens = 0, compares = 0, regexes = 0, descended = false, listed = false, odd = false;
  const at = (c: string) => cs[i] === c;
  const take = (c: string) => (cs[i] === c ? (i++, true) : false);
  const eat = (c: string) => { if (!take(c)) stop("Unreadable"); };
  const run = (re: RegExp) => { const s = i; while (i < cs.length && re.test(cs[i])) i++; return cs.slice(s, i).join(""); };
  const blanks = () => run(/^[ \t\r\n]$/);
  const first = (c: string|undefined) => c !== undefined && (/^[A-Za-z_]$/.test(c) || c.codePointAt(0)! >= 0x80);
  const bad = (b: boolean) => { if (b) odd = true; };
  const name = () => { if (!first(cs[i])) stop("Unreadable"); i++; while (first(cs[i]) || /^\d$/.test(cs[i] ?? "")) i++; };
  function segments(): boolean {
    let single = true, after = false;
    for (;;) {
      const gap = blanks() !== "";
      if (take(".")) {
        if (take(".")) {
          bad(gap);
          if (filters > 0) stop("DescendInFilter");
          if (descended) stop("SecondDescend");
          if (after) stop("AfterList");
          descended = true; single = false;
          if (at("[")) { if (bracket().list) after = true; continue; }
        }
        if (take("*")) { if (after) stop("AfterList"); single = false; } else name();
      } else if (at("[")) {
        const b = bracket();
        if (after && !b.single) stop("AfterList");
        after ||= b.list; single &&= b.single;
      } else return single;
    }
  }
  function bracket() {
    eat("["); let single = true, items = 0;
    for (;;) {
      blanks();
      if (i >= cs.length || at("]")) stop("Unreadable");
      items++;
      if (items > 16) stop("LongList");
      if (items === 2) { if (listed) stop("SecondList"); listed = true; single = false; }
      const c = cs[i];
      if (take("*")) single = false;
      else if (c === "'" || c === '"') str();
      else if (take("?")) { single = false; filters++; if (filters > 5) stop("FilterDepth"); conditions(); filters--; }
      else if (/^[-:\d]$/.test(c)) {
        const t = run(/^[-:\d \t\r\n]$/).replace(/[ \t\r\n]+$/, "");
        if (t.includes(":")) single = false;
        bad(!(t.includes(":") ? SLICE : INDEX).test(t) || (t.match(/\d+/g) ?? []).some((n) => Number(n) > Number.MAX_SAFE_INTEGER));
      } else stop("Unreadable");
      blanks();
      if (take(",")) continue;
      eat("]"); return { single, list: items > 1 };
    }
  }
  function str() {
    const q = cs[i++]; let j = '"';
    for (;;) {
      if (i >= cs.length) stop("Unreadable");
      const c = cs[i++];
      if (c === q) break;
      if (c === "\\") { if (i >= cs.length) stop("Unreadable"); const d = cs[i++]; bad(d === '"' && q === "'"); bad(d === "u" && /^(?:d[89abAB]|D[89ab](?<=[ab]))$/.test((cs[i] ?? "") + (cs[i + 1] ?? ""))); j += d === "'" && q === "'" ? "'" : "\\" + d; }
      else j += c === '"' ? '\\"' : c;
    }
    let v = ""; try { v = JSON.parse(j + '"'); } catch { stop("Unreadable"); }
    if (!(v as any).isWellFormed()) stop("Unreadable");
  }
  function conditions() { for (;;) { blanks(); condition(); blanks(); const c = cs[i]; if (c !== "&" && c !== "|") return; i++; eat(c); } }
  const open = () => { eat("("); if (++parens > 32) stop("ParenDepth"); };
  const close = () => { blanks(); eat(")"); parens--; };
  function condition() {
    const neg = take("!"); blanks();
    if (at("(")) { open(); conditions(); close(); return; }
    const l = operand();
    if (l.t === "root" && !l.one) stop("RootInFilter");
    const alone = () => bad(l.t === "lit" || (l.t === "fn" && l.value));
    if (neg) return alone();
    blanks();
    if (take("=") || take("!")) eat("="); else if (take("<") || take(">")) take("="); else return alone();
    blanks();
    const r = operand();
    if (l.t !== "lit" && r.t !== "lit" && ++compares > 4) stop("ManyCompares");
    if (r.t === "root" && (!r.one || l.t === "root")) stop("RootInFilter");
    for (const o of [l, r]) bad(!isValue(o));
  }
  const isValue = (o: Op) => (o.t === "fn" ? o.value : o.one);
  function operand(): Op {
    const c = cs[i] ?? stop("Unreadable");
    if (take("@")) return { t: "rel", one: segments() };
    if (take("$")) return { t: "root", one: segments() };
    if (c === "'" || c === '"') { str(); return { t: "lit", one: true }; }
    if (/^[-\d]$/.test(c)) { const t = run(/^[-+.eE\d]$/); bad(!NUMBER.test(t) || !Number.isFinite(Number(t))); return { t: "lit", one: true }; }
    if (/^[a-z]$/.test(c)) return word();
    return stop("Unreadable");
  }
  function argument(nodes: boolean) { open(); blanks(); const o = operand(); if (o.t === "root") stop("RootInFilter"); bad(nodes ? o.t !== "rel" : !isValue(o)); }
  function word(): Op {
    const w = run(/^[a-z0-9_]$/);
    if (w === "true" || w === "false" || w === "null") return { t: "lit", one: true };
    if (w === "length" || w === "count" || w === "value") argument(w !== "length");
    else if (w === "match" || w === "search") {
      argument(false); blanks(); eat(","); blanks();
      if (i >= cs.length || at(")")) stop("Unreadable");
      if (!at("'") && !at('"')) stop("RegexNotLiteral");
      str(); if (++regexes > 4) stop("ManyRegexes");
    } else stop("Unreadable");
    close();
    return { t: "fn", value: w !== "match" && w !== "search", one: true };
  }
  try {
    eat("$"); segments();
    if (i < cs.length) stop("Unreadable");
    bad(/[ \t\r\n]$/.test(path));
    return strict && odd ? "Unreadable" : "ok";
  } catch (e) { if (e instanceof Stop) return e.why; throw e; }
}
