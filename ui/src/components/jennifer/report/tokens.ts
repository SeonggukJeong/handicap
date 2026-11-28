import type { CSSProperties } from "react";

/** 목업 `docs/superpowers/mockups/2026-11-28-jennifer-report.html` `:root`의 밝은 값. */
export const C = {
  fg: "#1b1e2b",
  muted: "#5d6377",
  line: "#dfe2ec",
  grid: "#eceef5",
  mean: "#2b3044",
  band: "#c9cede",
  accent: "#4f46e5",
  accentSoft: "#eef0ff",
  surface: "#ffffff",
  warnBg: "#fff6e0",
  warnFg: "#7a5200",
} as const;

/** 한글 낱말 안에서 줄을 바꾸지 않는다. 끊을 곳이 없는 긴 글자는 아무 데서나 끊는다. */
export const WRAP = { wordBreak: "keep-all", overflowWrap: "anywhere" } satisfies CSSProperties;
