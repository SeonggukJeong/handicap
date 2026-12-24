// 「요청별 목표와 실제」 절이 함께 쓰는 숫자 글자.
import { countText } from "../../run/mix/mixView";
import { latencyShown, latencyUnitText } from "../format";

/** 늘면 `+`, 줄면 U+2212 `−`. `v`는 정수. */
export const signedText = (v: number): string =>
  v === 0 ? "0" : `${v > 0 ? "+" : "−"}${countText(Math.abs(v))}`;

/** 화면의 응답 시간 글자. 값이 없으면 「–」. */
export const latencyText = (us: number | null): string =>
  us === null ? "–" : latencyUnitText(latencyShown(Math.floor(us / 1000), us));
