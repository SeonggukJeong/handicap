const COMPACT = new Intl.NumberFormat("en-US", { notation: "compact", maximumFractionDigits: 2 });

/** y축 눈금 표기: 1000 미만은 그대로, 그 이상은 K·M·B. 툴팁에는 쓰지 않는다. */
export function formatAxisTick(v: number): string {
  return Math.abs(v) < 1000 ? String(v) : COMPACT.format(v);
}
