import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { ConnectionModeNote } from "../ConnectionModeNote";

const TAIL =
  "응답 시간 차이에 연결을 맺는 시간이 섞여 있을 수 있어, 서버가 빨라지거나 느려졌다고 보기 어렵습니다.";

describe("ConnectionModeNote", () => {
  it("run 둘이면 글 한 덩어리이고 단추가 없다", () => {
    const rest = `(기준 run: 기록 없음, 비교 run: 연결 이어 쓰기). ${TAIL}`;
    render(
      <ConnectionModeNote
        notice={{
          many: false,
          lead: "두 run의 연결 방식이 다릅니다",
          rest,
          runs: [
            { id: "a", name: "none", baseline: true },
            { id: "b", name: "reuse", baseline: false },
          ],
        }}
        labels={{}}
      />,
    );
    const status = screen.getByRole("status");
    expect(status.textContent).toBe(`두 run의 연결 방식이 다릅니다 ${rest}`);
    expect(status.querySelector("b")?.textContent).toBe("두 run의 연결 방식이 다릅니다");
    expect(status.className).toContain("border-amber-300");
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("셋 이상이면 상자 안의 목록이 접힌 채로 있고 펼치면 run마다 한 줄", async () => {
    const user = userEvent.setup();
    render(
      <ConnectionModeNote
        notice={{
          many: true,
          lead: "run마다 연결 방식이 다릅니다.",
          rest: TAIL,
          runs: [
            { id: "a", name: "none", baseline: true },
            { id: "b", name: "reuse", baseline: false },
            { id: "c", name: "reuse", baseline: false },
            { id: "d", name: "per_iteration", baseline: false },
          ],
        }}
        labels={{ a: "#A1B2C3", b: "#D4E5F6", c: "#G7H8J9", d: "#K1M2N3" }}
      />,
    );
    const status = screen.getByRole("status");
    const toggle = within(status).getByRole("button", {
      name: "run별 연결 방식 — 연결 이어 쓰기 2개 · 반복마다 새 연결 1개 · 기록 없음 1개",
    });
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    expect(toggle).not.toHaveAttribute("aria-controls");
    expect(screen.queryByRole("listitem")).toBeNull();

    await user.click(toggle);
    expect(toggle).toHaveAttribute("aria-expanded", "true");
    const list = document.getElementById(toggle.getAttribute("aria-controls") as string);
    expect(status).toContainElement(list);
    const rows = within(list as HTMLElement).getAllByRole("listitem");
    expect(rows.map((r) => r.textContent)).toEqual([
      "기준 run #A1B2C3 — 기록 없음",
      "비교 run #D4E5F6 — 연결 이어 쓰기",
      "비교 run #G7H8J9 — 연결 이어 쓰기",
      "비교 run #K1M2N3 — 반복마다 새 연결",
    ]);
    expect(rows[0].querySelector("b")?.textContent).toBe("기준 run");
    expect(rows[1].querySelector("b")).toBeNull();
  });

  it("셋 중 하나를 읽지 못해 목록이 둘이어도 단추가 있고 펼치면 두 줄", async () => {
    const user = userEvent.setup();
    render(
      <ConnectionModeNote
        notice={{
          many: true,
          lead: "run마다 연결 방식이 다릅니다.",
          rest: TAIL,
          runs: [
            { id: "a", name: "reuse", baseline: true },
            { id: "b", name: "per_iteration", baseline: false },
          ],
        }}
        labels={{}}
      />,
    );
    await user.click(screen.getByRole("button"));
    expect(screen.getAllByRole("listitem")).toHaveLength(2);
  });

  it("0개인 이름은 단추 글에서 뺀다", () => {
    render(
      <ConnectionModeNote
        notice={{
          many: true,
          lead: "run마다 연결 방식이 다릅니다.",
          rest: TAIL,
          runs: [
            { id: "a", name: "reuse", baseline: true },
            { id: "b", name: "reuse", baseline: false },
            { id: "c", name: "per_iteration", baseline: false },
          ],
        }}
        labels={{}}
      />,
    );
    expect(screen.getByRole("button").textContent).toBe(
      "▸ run별 연결 방식 — 연결 이어 쓰기 2개 · 반복마다 새 연결 1개",
    );
  });
});
