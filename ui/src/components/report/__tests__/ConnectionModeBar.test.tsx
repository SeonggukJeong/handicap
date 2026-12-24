import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { Report } from "../../../api/schemas";
import { ConnectionModeBar } from "../ConnectionModeBar";

const win = { t_unix_s: 1, count: 5 } as unknown as Report["windows"][number];

const REUSE_DESC =
  "연결을 다시 쓰도록 실행했습니다. 서버가 연결을 끊으면 새로 맺고, 그 시간은 응답 시간에 들어갑니다.";
const PER_ITERATION_DESC =
  "시나리오를 한 번 돌 때마다 연결을 새로 엽니다. 응답 시간에 연결을 맺는 시간이 들어갑니다.";
const DIALOG_REUSE_DESC =
  "한 번 연 연결을 계속 다시 씁니다. 응답 시간에 연결을 맺는 시간이 거의 섞이지 않습니다.";

type Status = Report["run"]["status"];

function bar(
  over: {
    connections?: Report["connections"];
    windows?: Report["windows"];
    status?: Status;
    wholeRunBadge?: boolean;
  } = {},
) {
  const run = {
    status: over.status ?? "completed",
    profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 2 },
  } as unknown as Report["run"];
  return render(
    <ConnectionModeBar
      report={{ run, windows: over.windows ?? [win], connections: over.connections }}
      wholeRunBadge={over.wholeRunBadge}
    />,
  );
}

describe("ConnectionModeBar", () => {
  it("이어 쓰기: 이름 칸·수·리포트용 설명", () => {
    bar({ connections: { mode: "reuse", opened: 312 } });
    expect(screen.getByText("연결 방식")).toBeInTheDocument();
    expect(screen.getByText("연결 이어 쓰기")).toHaveClass("bg-slate-100", "rounded-full");
    expect(screen.getByText("새 연결 312개")).toBeInTheDocument();
    expect(screen.getByText(REUSE_DESC)).toBeInTheDocument();
    expect(screen.queryByText(DIALOG_REUSE_DESC)).toBeNull();
  });

  it("반복마다 새 연결: 강조색 이름 칸, 쉼표, 실행 창의 설명", () => {
    bar({ connections: { mode: "per_iteration", opened: 1234567 } });
    expect(screen.getByText("반복마다 새 연결")).toHaveClass("bg-accent-50", "text-accent-800");
    expect(screen.getByText("새 연결 1,234,567개")).toBeInTheDocument();
    expect(screen.getByText(PER_ITERATION_DESC)).toBeInTheDocument();
  });

  it("0개는 0개다", () => {
    bar({ connections: { mode: "reuse", opened: 0 } });
    expect(screen.getByText("새 연결 0개")).toBeInTheDocument();
  });

  it("수를 모르면 「—」이고 실패 표지도 전체 구간 표지도 없다", () => {
    bar({
      connections: { mode: "reuse", opened: null },
      status: "failed",
      wholeRunBadge: true,
    });
    expect(screen.getByText("새 연결 —")).toBeInTheDocument();
    expect(screen.queryByText(/받은 보고까지/)).toBeNull();
    expect(screen.queryByText("전체 구간")).toBeNull();
  });

  it.each(["failed", "aborted"] as const)("%s run의 수 뒤에 (받은 보고까지)", (status) => {
    bar({ connections: { mode: "reuse", opened: 1204 }, status });
    expect(screen.getByText("새 연결 1,204개 (받은 보고까지)")).toBeInTheDocument();
  });

  it("completed run에는 (받은 보고까지)가 없다", () => {
    bar({ connections: { mode: "reuse", opened: 1204 } });
    expect(screen.queryByText(/받은 보고까지/)).toBeNull();
  });

  it("connections가 없으면 「기록 없음」과 옛 run 설명 — 수도 전체 구간도 없다", () => {
    bar({ wholeRunBadge: true });
    expect(screen.getByText("기록 없음")).toHaveClass("bg-slate-100");
    expect(
      screen.getByText("연결 방식을 기록하기 전 버전에서 돌린 run입니다."),
    ).toBeInTheDocument();
    expect(screen.queryByText(/새 연결/)).toBeNull();
    expect(screen.queryByText("전체 구간")).toBeNull();
  });

  it("전체 구간 표지는 수와 (받은 보고까지) 뒤에 온다", () => {
    bar({ connections: { mode: "reuse", opened: 5 }, status: "aborted", wholeRunBadge: true });
    const count = screen.getByText("새 연결 5개 (받은 보고까지)");
    const badge = screen.getByText("전체 구간");
    expect(count.compareDocumentPosition(badge) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("windows가 비면 아무것도 그리지 않는다", () => {
    const { container } = bar({ windows: [], connections: { mode: "reuse", opened: 1 } });
    expect(container).toBeEmptyDOMElement();
  });
});
