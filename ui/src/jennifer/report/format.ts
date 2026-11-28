export function fmtClock(ms: number): { m: number; s: number } {
  const total = Math.floor(ms / 1000);
  return { m: Math.floor(total / 60), s: total % 60 };
}

export function niceTop(max: number): number {
  if (!(max > 0)) return 1;
  const v = max * 1.05;
  const e = Math.pow(10, Math.floor(Math.log10(v)));
  const f = v / e;
  const n = f <= 1 ? 1 : f <= 2 ? 2 : f <= 2.5 ? 2.5 : f <= 5 ? 5 : 10;
  return n * e;
}

export function digitsFor(top: number): number {
  return top < 10 ? 2 : top < 100 ? 1 : 0;
}

export function fmtValue(v: number | null, digits: number): string {
  if (v === null) return "–";
  return v.toLocaleString("ko-KR", {
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  });
}

export function tickLabels(endMs: number): { ms: number; unit: "m" | "s"; n: string }[] {
  const unit = endMs < 300_000 ? "s" : "m";
  const out: { ms: number; unit: "m" | "s"; n: string }[] = [];
  for (let i = 0; i <= 5; i++) {
    const ms = (endMs * i) / 5;
    const n = unit === "s" ? Math.round(ms / 1000) : Math.round((ms / 60_000) * 10) / 10;
    out.push({ ms, unit, n: String(n) });
  }
  return out;
}

/** 포인터 x(화면 픽셀) → 시각(ms). 그래프 폭을 모르면(rectWidth ≤ 0) null. 결과는 [0, endMs]로 자른다. */
export function pxToMs(
  clientX: number,
  rectLeft: number,
  rectWidth: number,
  viewW: number,
  ml: number,
  mr: number,
  endMs: number,
): number | null {
  const plotW = viewW - ml - mr;
  if (!(rectWidth > 0) || !(plotW > 0)) return null;
  // 곱셈을 나눗셈보다 먼저 한다: 나눗셈을 먼저 하면 폭 720에서 4999.999999999999가 나온다.
  const frac = Math.min(
    1,
    Math.max(0, ((clientX - rectLeft) * viewW - ml * rectWidth) / (plotW * rectWidth)),
  );
  return frac * endMs;
}

export function fmtAuto(v: number): string {
  return fmtValue(v, digitsFor(niceTop(v)));
}
