import { deriveLoadMode } from "../components/run/loadModel";
import type { ConnectionMode, Profile } from "./schemas";

export type { ConnectionMode };

/** 화면에 보이는 방식 이름의 종류. 저장된 값이 없으면 "none". */
export type ConnectionName = ConnectionMode | "none";

/** 저장된 값. 키가 없으면 VU run은 「이어 쓰기」, 도착률 run은 null(어느 쪽도 아니다). */
export function effectiveConnectionMode(p: Profile): ConnectionMode | null {
  return p.connection_mode ?? (deriveLoadMode(p).loadModel === "open" ? null : "reuse");
}
