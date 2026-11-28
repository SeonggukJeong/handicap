export type Pt = [number, number];

type Seg = [Pt, Pt, Pt, Pt];

function pt(p: Pt): string {
  return `${p[0].toFixed(1)} ${p[1].toFixed(1)}`;
}

/** Fritsch–Carlson 단조 3차 보간: 구간마다 [시작, 제어점1, 제어점2, 끝]. 점이 2개 미만이면 빈 배열. */
function segs(P: Pt[]): Seg[] {
  const n = P.length;
  if (n < 2) return [];
  const d: number[] = [];
  for (let k = 0; k < n - 1; k++) {
    const dx = P[k + 1][0] - P[k][0];
    d.push(dx > 0 ? (P[k + 1][1] - P[k][1]) / dx : 0);
  }
  const m: number[] = [d[0]];
  for (let k = 1; k < n - 1; k++) {
    m.push(d[k - 1] * d[k] <= 0 ? 0 : (d[k - 1] + d[k]) / 2);
  }
  m.push(d[n - 2]);
  for (let k = 0; k < n - 1; k++) {
    if (d[k] === 0) {
      m[k] = 0;
      m[k + 1] = 0;
      continue;
    }
    const a = m[k] / d[k];
    const b = m[k + 1] / d[k];
    const q = a * a + b * b;
    if (q > 9) {
      const t = 3 / Math.sqrt(q);
      m[k] = t * a * d[k];
      m[k + 1] = t * b * d[k];
    }
  }
  const out: Seg[] = [];
  for (let k = 0; k < n - 1; k++) {
    const h = (P[k + 1][0] - P[k][0]) / 3;
    out.push([
      P[k],
      [P[k][0] + h, P[k][1] + m[k] * h],
      [P[k + 1][0] - h, P[k + 1][1] - m[k + 1] * h],
      P[k + 1],
    ]);
  }
  return out;
}

function runs(points: (Pt | null)[]): Pt[][] {
  const out: Pt[][] = [];
  let cur: Pt[] | null = null;
  for (const p of points) {
    if (p === null) {
      cur = null;
      continue;
    }
    if (cur === null) {
      cur = [];
      out.push(cur);
    }
    cur.push(p);
  }
  return out;
}

function fwd(P: Pt[]): string {
  if (P.length === 1) return `M${pt(P[0])}h0.01`;
  return (
    `M${pt(P[0])}` +
    segs(P)
      .map((s) => `C${pt(s[1])} ${pt(s[2])} ${pt(s[3])}`)
      .join("")
  );
}

function back(P: Pt[]): string {
  return segs(P)
    .reverse()
    .map((s) => `C${pt(s[2])} ${pt(s[1])} ${pt(s[0])}`)
    .join("");
}

export function linePath(points: (Pt | null)[]): string {
  return runs(points).map(fwd).join("");
}

/** hi나 lo 어느 한쪽이라도 null인 자리에서 구간을 나눈다. 점 하나짜리 구간은 그리지 않는다. */
export function bandPath(hi: (Pt | null)[], lo: (Pt | null)[]): string {
  let out = "";
  let cur: { h: Pt[]; l: Pt[] } | null = null;
  const flush = () => {
    if (cur && cur.h.length >= 2) {
      out += fwd(cur.h) + `L${pt(cur.l[cur.l.length - 1])}` + back(cur.l) + "Z";
    }
    cur = null;
  };
  for (let i = 0; i < hi.length; i++) {
    const h = hi[i];
    const l = lo[i] ?? null;
    if (h === null || l === null) {
      flush();
      continue;
    }
    if (cur === null) cur = { h: [], l: [] };
    cur.h.push(h);
    cur.l.push(l);
  }
  flush();
  return out;
}

/** 양옆 자리가 모두 비었거나 없는 자리 — 선·띠로는 보이지 않는 점. */
export function isLone(has: (i: number) => boolean, i: number, n: number): boolean {
  return has(i) && !(i > 0 && has(i - 1)) && !(i < n - 1 && has(i + 1));
}

/** 선(`linePath`)으로는 보이지 않는 홀로 선 표본의 점 좌표. */
export function loneDotsOf(pts: (Pt | null)[]): Pt[] {
  const out: Pt[] = [];
  for (let i = 0; i < pts.length; i++) {
    const pt = pts[i];
    if (pt !== null && isLone((k) => pts[k] !== null, i, pts.length)) out.push(pt);
  }
  return out;
}
