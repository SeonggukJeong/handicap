// 표 아래 오류 상자와 빨간 칸을 잇는 값.
import { createContext, useContext } from "react";
import type { MixError } from "./mixDraft";

const SHOWN_ERRORS = 3;

/** 상자에 적히는 오류. 나머지는 「외 n개」로만 센다. */
export const listedErrors = (errors: MixError[]): MixError[] => errors.slice(0, SHOWN_ERRORS);

export const MixErrorBoxContext = createContext<string | undefined>(undefined);

/** 오류 상자의 id — `RequestMixEditor` 안에서만 있다(`chart`로 넘긴 것도 포함). 상자는 오류가 있을 때만 그려진다. */
export const useMixErrorBoxId = (): string | undefined => useContext(MixErrorBoxContext);
