import { deriveLoadMode } from "../components/run/loadModel";
import type { Profile } from "./schemas";

export type ConnectionMode = "reuse" | "per_iteration";

/** 저장된 값. 키가 없으면 VU run은 「이어 쓰기」, 도착률 run은 null(어느 쪽도 아니다). */
export function effectiveConnectionMode(p: Profile): ConnectionMode | null {
  return p.connection_mode ?? (deriveLoadMode(p).loadModel === "open" ? null : "reuse");
}
