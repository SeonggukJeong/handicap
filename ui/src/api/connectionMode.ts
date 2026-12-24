import { deriveLoadMode } from "../components/run/loadModel";
import { ProfileSchema, type ConnectionMode, type Profile, type Report } from "./schemas";

export type { ConnectionMode };

/** 화면에 보이는 방식 이름의 종류. 저장된 값이 없으면 "none". */
export type ConnectionName = ConnectionMode | "none";

/** 저장된 값. 키가 없으면 VU run은 「이어 쓰기」, 도착률 run은 null(어느 쪽도 아니다). */
export function effectiveConnectionMode(p: Profile): ConnectionMode | null {
  return p.connection_mode ?? (deriveLoadMode(p).loadModel === "open" ? null : "reuse");
}

/** 비교하는 run마다의 실효 방식(순서 그대로). 방식이 저장된 run이 하나도 없으면 null = 견주지 않는다.
 * 칸이 null인 run = 저장된 방식도 없고 프로필도 읽지 못함 — 견주는 데서 뺀다. */
export function comparedConnections(
  reports: Array<Pick<Report, "run" | "connections">>,
): Array<ConnectionName | null> | null {
  let stored = false;
  const names = reports.map((r): ConnectionName | null => {
    const parsed = ProfileSchema.safeParse(r.run.profile);
    if (r.connections || (parsed.success && parsed.data.connection_mode)) stored = true;
    if (r.connections) return r.connections.mode;
    return parsed.success ? (effectiveConnectionMode(parsed.data) ?? "none") : null;
  });
  return stored ? names : null;
}
