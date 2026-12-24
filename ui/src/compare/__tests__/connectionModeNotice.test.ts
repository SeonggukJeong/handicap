import { describe, expect, it } from "vitest";
import type { Report } from "../../api/schemas";
import { connectionModeNotice } from "../connectionModeNotice";

const TAIL =
  "응답 시간 차이에 연결을 맺는 시간이 섞여 있을 수 있어, 서버가 빨라지거나 느려졌다고 보기 어렵습니다.";
const BASE = { vus: 1, duration_seconds: 5 };

const report = (id: string, mode?: "reuse" | "per_iteration", profile: unknown = BASE) =>
  ({
    run: { id, profile },
    connections: mode ? { mode, opened: 1 } : undefined,
  }) as unknown as Report;
const broken = (id: string) => report(id, undefined, { vus: "x" });

describe("connectionModeNotice", () => {
  it("방식이 같으면 null", () => {
    expect(connectionModeNotice([report("a"), report("b", "reuse")], "a")).toBeNull();
  });

  it("저장된 방식이 하나도 없으면 null", () => {
    const rate = report("b", undefined, { ...BASE, target_rps: 10 });
    expect(connectionModeNotice([report("a"), rate], "a")).toBeNull();
  });

  it("읽을 수 없는 run 하나와 새 run 하나면 null", () => {
    expect(connectionModeNotice([broken("a"), report("b", "per_iteration")], "a")).toBeNull();
  });

  it("run 둘: 기준 run이 둘째여도 「기준 run:」에 기준의 이름", () => {
    const n = connectionModeNotice([report("a", "per_iteration"), report("b", "reuse")], "b");
    expect(n?.many).toBe(false);
    expect(n?.lead).toBe("두 run의 연결 방식이 다릅니다");
    expect(n?.rest).toBe(`(기준 run: 연결 이어 쓰기, 비교 run: 반복마다 새 연결). ${TAIL}`);
    expect(n?.runs).toEqual([
      { id: "a", name: "per_iteration", baseline: false },
      { id: "b", name: "reuse", baseline: true },
    ]);
  });

  it("run 셋 이상은 Many 글이고, 읽을 수 없는 run은 목록에서 뺀다", () => {
    const n = connectionModeNotice(
      [broken("x"), report("a", "reuse"), report("b", "per_iteration")],
      "a",
    );
    expect(n?.many).toBe(true);
    expect(n?.lead).toBe("run마다 연결 방식이 다릅니다.");
    expect(n?.rest).toBe(TAIL);
    expect(n?.runs).toEqual([
      { id: "a", name: "reuse", baseline: true },
      { id: "b", name: "per_iteration", baseline: false },
    ]);
  });
});
