import { useEffect, useState } from "react";
import { PoolCapacityError } from "../../api/client";
import type { Profile } from "../../api/schemas";
import { deriveLoadMode } from "./loadModel";
import { scaleVuStages } from "./sizing";

export type CapacityMode = "fixed" | "open" | "curve";

/** 용량 부족 팝업이 줄일 칸을 정하는 모드 — deriveLoadMode 단일 소스. */
export function capacityMode(p: Profile): CapacityMode {
  const m = deriveLoadMode(p);
  if (m.loadModel === "closed" && m.rateMode === "curve") return "curve";
  if (m.loadModel === "open") return "open";
  return "fixed";
}

/** 프로필을 용량에 맞게 줄인 새 객체. 곡선은 최고점(requested)을 기준으로 비례 축소. */
export function reduceProfileToCapacity(
  p: Profile,
  achievable: number,
  requested: number,
): Profile {
  const mode = capacityMode(p);
  if (mode === "curve") {
    const scaled = scaleVuStages(
      (p.vu_stages ?? []).map((s) => ({
        target: String(s.target),
        duration_seconds: String(s.duration_seconds),
      })),
      achievable,
      requested,
    );
    return {
      ...p,
      vu_stages: scaled.map((s) => ({
        target: Number(s.target),
        duration_seconds: Number(s.duration_seconds),
      })),
    };
  }
  if (mode === "open") return { ...p, max_in_flight: achievable };
  return { ...p, vus: achievable };
}

export type CapacityConflict = {
  profile: Profile;
  achievable: number;
  requested: number;
  workerCount: number | null;
};

/** 용량 409를 mutation 상태에서 따로 들고 있는다. pending(새 시도 시작)엔 그대로 두고, 밖에서 reset돼 idle이 되면 지운다. */
export function useCapacityConflict(m: {
  status: string;
  error: unknown;
  variables: { profile: Profile } | undefined;
  reset: () => void;
}): { conflict: CapacityConflict | null; cancel: () => void } {
  const [conflict, setConflict] = useState<CapacityConflict | null>(null);
  const { status, error, variables } = m;
  useEffect(() => {
    if (error instanceof PoolCapacityError) {
      if (variables) {
        setConflict({
          profile: variables.profile,
          achievable: error.achievable_vus,
          requested: error.requested_vus,
          workerCount: error.worker_count,
        });
      }
    } else if (error != null || status === "success" || status === "idle") {
      setConflict(null);
    }
  }, [status, error, variables]);
  return {
    conflict,
    cancel: () => {
      setConflict(null);
      m.reset();
    },
  };
}
