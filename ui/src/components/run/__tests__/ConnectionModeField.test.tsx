import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import type { ConnectionMode } from "../../../api/connectionMode";
import type { RequestMix } from "../../../api/schemas";
import { parseScenarioDoc } from "../../../scenario/yamlDoc";
import { ConnectionModeField } from "../ConnectionModeField";
import type { LoadModelState } from "../loadModel";
import { STAIR_DEFAULTS } from "../stair";

// 글은 카탈로그를 거치지 않고 카피 표의 글자를 그대로 적는다.
const QUESTION = "시험할 주소에 실제로 누가 접속하나요?";
const REUSE = "다른 서버나 Gateway → 연결 이어 쓰기";
const FRESH = "사용자의 브라우저나 앱 → 반복마다 새 연결";
const GUIDE = "무엇을 골라야 할지 모르겠어요";
const VU_NOTE = "VU가 많거나 응답이 빠르면 부하 PC의 포트가 모자랄 수 있습니다.";
const portText = (p: string, n: string, c: string) =>
  `부하 PC가 먼저 막힐 수 있습니다. 최고 초당 ${p}번, 부하 PC ${n}대 기준으로 한 대가 4분 안에 연결을 최대 ${c}개 새로 엽니다. 시나리오가 여러 서버를 부르거나 요청을 동시에 보내면 더 열릴 수 있습니다. Windows PC 한 대는 약 16,000개부터 새 연결을 못 열 수 있습니다. 부하 PC를 늘리거나 목표를 낮추세요.`;

const MIX: RequestMix = {
  entry: "rate",
  rows: [{ start: true }],
  points: [{ name: "", at_seconds: 0, values: [3] }],
  repeat: 1,
  length_seconds: 60,
};

function state(over: Partial<LoadModelState> = {}): LoadModelState {
  return {
    loadModel: "closed",
    rateMode: "fixed",
    vus: 5,
    duration: 30,
    rampUp: 0,
    rampOpen: 0,
    discard: 0,
    targetRps: "100",
    maxInFlight: "200",
    stages: [{ target: "100", duration_seconds: "30" }],
    thinkMin: "",
    thinkMax: "",
    thinkSeed: "",
    rampDown: "graceful",
    workerCount: "1",
    gracefulCap: "",
    stair: STAIR_DEFAULTS,
    requestMix: MIX,
    ...over,
  };
}

const open = (targetRps: string, duration: number) =>
  state({ loadModel: "open", targetRps, duration });

/** `close`에 든 이름의 스텝만 `Connection: close` 헤더를 단다. */
function scenario(close: string[]) {
  const names = [...close, "헤더 없는 스텝"];
  const steps = names.map((name, i) => {
    const headers = i < close.length ? ", headers: { Connection: close }" : "";
    return `  - { id: "01HX000000000000000000000${i}", name: ${JSON.stringify(name)}, type: http, request: { method: GET, url: "http://h/x"${headers} }, assert: [] }`;
  });
  const r = parseScenarioDoc(`version: 1\nname: t\nsteps:\n${steps.join("\n")}\n`);
  if (!("model" in r)) throw new Error(`parse failed: ${r.error}`);
  return r.model;
}

type Props = Parameters<typeof ConnectionModeField>[0];

function setup(over: Partial<Props> = {}) {
  const props: Props = {
    value: "reuse",
    onChange: vi.fn(),
    scenario: scenario([]),
    loadState: state(),
    mixPlan: null,
    availablePcs: 1,
    ...over,
  };
  const utils = render(<ConnectionModeField {...props} />);
  return { ...utils, props };
}

const radio = (name: string) => screen.getByRole("radio", { name });

describe("ConnectionModeField 칸", () => {
  it.each<[ConnectionMode, string, string]>([
    ["reuse", REUSE, FRESH],
    ["per_iteration", FRESH, REUSE],
  ])("value=%s면 그 칸만 고른다", (value, on, off) => {
    setup({ value });
    expect(screen.getByRole("radiogroup", { name: QUESTION })).toBeInTheDocument();
    expect(screen.getAllByRole("radio")).toHaveLength(2);
    expect(radio(on)).toBeChecked();
    expect(radio(off)).not.toBeChecked();
  });

  it("둘째를 누르면 per_iteration을 한 번 알린다", async () => {
    const { props } = setup();
    await userEvent.click(radio(FRESH));
    expect(props.onChange).toHaveBeenCalledTimes(1);
    expect(props.onChange).toHaveBeenCalledWith("per_iteration");
  });

  it("질문 아래 글·설명·예·꼬리표를 그리고 설명과 예를 라디오에 잇는다", () => {
    setup();
    expect(
      screen.getByText("잘 모르겠으면 「연결 이어 쓰기」를 그대로 두세요."),
    ).toBeInTheDocument();
    expect(screen.getByText("기본")).toBeInTheDocument();
    expect(radio(REUSE)).toHaveAccessibleDescription(
      "한 번 연 연결을 계속 다시 씁니다. 응답 시간에 연결을 맺는 시간이 거의 섞이지 않습니다. 예: 사내 시스템끼리 부르는 API, Gateway 뒤에 있는 서비스",
    );
    expect(radio(FRESH)).toHaveAccessibleDescription(
      "시나리오를 한 번 돌 때마다 연결을 새로 엽니다. 응답 시간에 연결을 맺는 시간이 들어갑니다. 예: 사용자가 직접 여는 웹 사이트, 새 접속이 몰리는 행사 첫날",
    );
  });

  it("꼬리표 「기본」은 첫째 칸에만 있다", () => {
    setup();
    expect(radio(REUSE).parentElement).toContainElement(screen.getByText("기본"));
    expect(radio(FRESH).parentElement).not.toHaveTextContent("기본");
  });

  it("첫째 칸 그림은 굵은 선 하나, 둘째 칸 그림은 가는 선", () => {
    setup();
    const widths = [REUSE, FRESH].map((name) =>
      radio(name).parentElement?.querySelector("svg path")?.getAttribute("stroke-width"),
    );
    expect(widths).toEqual(["3", "1.5"]);
  });

  it("그림 둘은 읽기 도구에서 숨긴다", () => {
    const { container } = setup();
    const pics = container.querySelectorAll('svg[aria-hidden="true"]');
    expect(pics).toHaveLength(2);
    pics.forEach((pic) => expect(pic.textContent).toBe("부하기서버"));
  });
});

describe("ConnectionModeField 안내", () => {
  it("접혀 있다가 누르면 목업의 글을 편다", async () => {
    setup();
    const button = screen.getByRole("button", { name: GUIDE });
    expect(button).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByText("연결이 뭔가요?")).toBeNull();

    await userEvent.click(button);
    expect(button).toHaveAttribute("aria-expanded", "true");
    expect(screen.getAllByRole("heading").map((h) => h.textContent)).toEqual([
      "연결이 뭔가요?",
      "상황별로 고르기",
      "잘못 고르면 어떻게 되나요?",
    ]);
    expect(
      screen.getByText(
        "요청을 보내기 전에 서버와 길을 트는 일입니다. 전화로 치면 「이어 쓰기」는 전화를 끊지 않고 여러 용건을 이어서 묻는 것이고, 「새 연결」은 사람이 바뀔 때마다 끊고 다시 거는 것입니다. 다시 거는 만큼 시간이 더 들고, 서버도 할 일이 늘어납니다.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "숫자의 뜻이 달라집니다. 서버끼리 부르는 API를 「새 연결」로 재면 실제보다 느리게 나옵니다. 고른 방식은 리포트에 적히니, 다르게 골라 한 번 더 돌려 비교해도 됩니다.",
      ),
    ).toBeInTheDocument();
    const rows = within(screen.getByRole("table"))
      .getAllByRole("row")
      .map((row) => Array.from(row.children).map((c) => c.textContent));
    expect(rows).toEqual([
      ["이런 시험이면", "이것을 고르세요"],
      ["화면 뒤에서 서버끼리 주고받는 API를 시험한다", "연결 이어 쓰기"],
      ["사용자가 Gateway로 접속하지만, 궁금한 것은 그 뒤 서비스의 성능이다", "연결 이어 쓰기"],
      ["개선 전후의 처리 성능을 비교한다", "연결 이어 쓰기 (두 번 모두 같은 방식으로)"],
      [
        "많은 사용자가 한꺼번에 접속할 때 앞단(Gateway·로드밸런서)이 버티는지 본다",
        "반복마다 새 연결",
      ],
      ["연결마다 사용자를 기억하는 서버를 시험한다 (예: Windows 통합 인증)", "반복마다 새 연결"],
    ]);
  });
});

describe("ConnectionModeField 포트 경고", () => {
  const warn = () => screen.queryByRole("status");

  it("한 대가 16,000개를 넘게 열면 값을 넣은 글을 보인다", () => {
    setup({ value: "per_iteration", loadState: open("2560", 600) });
    expect(screen.getByRole("status").textContent).toBe(portText("2,560", "1", "614,400"));
  });

  it("정확히 16,000이면 없고 16,100이면 있다", () => {
    const at = setup({ value: "per_iteration", loadState: open("100", 160) });
    expect(warn()).toBeNull();
    at.unmount();
    setup({ value: "per_iteration", loadState: open("100", 161) });
    expect(screen.getByRole("status").textContent).toBe(portText("100", "1", "16,100"));
  });

  it("같은 부하라도 이어 쓰기면 없다", () => {
    setup({ value: "reuse", loadState: open("2560", 600) });
    expect(warn()).toBeNull();
  });

  it("요청별은 미리 계산한 최고 시작 수를 쓴다", () => {
    setup({
      value: "per_iteration",
      loadState: state({ loadModel: "open", rateMode: "mix" }),
      mixPlan: { peak_starts: 330.04, total_seconds: 600 },
    });
    expect(screen.getByRole("status").textContent).toContain("최고 초당 330번");
    expect(screen.getByRole("status").textContent).toContain("최대 79,210개");
  });

  it("최고 초당 수는 소수 한 자리까지 적는다", () => {
    setup({
      value: "per_iteration",
      loadState: state({ loadModel: "open", rateMode: "mix" }),
      mixPlan: { peak_starts: 330.46, total_seconds: 600 },
    });
    expect(screen.getByRole("status").textContent).toContain("최고 초당 330.5번");
  });

  it("부하 PC 수로 나눈다", () => {
    setup({ value: "per_iteration", loadState: open("2560", 600), availablePcs: 4 });
    expect(screen.getByRole("status").textContent).toBe(portText("2,560", "4", "153,600"));
  });
});

describe("ConnectionModeField VU 안내", () => {
  it("VU run에서 새 연결이면 둘째 칸에 보이고 라디오가 가리킨다", () => {
    setup({ value: "per_iteration" });
    const note = screen.getByText(VU_NOTE);
    expect(radio(FRESH).getAttribute("aria-describedby")?.split(" ")).toContain(note.id);
    expect(radio(FRESH).parentElement).toContainElement(note);
  });

  it.each<[string, Partial<Props>]>([
    ["이어 쓰기", { value: "reuse" }],
    ["도착률 run", { value: "per_iteration", loadState: open("100", 60) }],
  ])("%s면 없다", (_, over) => {
    setup(over);
    expect(screen.queryByText(VU_NOTE)).toBeNull();
  });
});

describe("ConnectionModeField 헤더 알림", () => {
  const TITLE = (n: number) => `이 시나리오의 스텝 ${n}개에 Connection: close 헤더가 있습니다.`;
  const BODY =
    " 이 스텝은 「연결 이어 쓰기」를 골라도 서버가 요청마다 연결을 끊을 수 있습니다. 연결을 이어 쓰게 하려면 시나리오에서 이 헤더를 끄세요.";

  it.each<ConnectionMode>(["reuse", "per_iteration"])("%s에서 보인다", (value) => {
    setup({ value, scenario: scenario(["주문 생성", "주문 조회"]) });
    expect(screen.getByRole("status").textContent).toBe(
      `${TITLE(2)}${BODY}스텝: 주문 생성, 주문 조회`,
    );
  });

  it.each<[string[], string]>([
    [["가", "나", "다"], "스텝: 가, 나, 다"],
    [["가", "나", "다", "라", "마"], "스텝: 가, 나, 다 외 2개"],
  ])("이름은 셋까지 적는다: %j", (names, line) => {
    setup({ scenario: scenario(names) });
    expect(screen.getByRole("status").textContent).toBe(`${TITLE(names.length)}${BODY}${line}`);
  });

  it("긴 이름은 글자 60개까지", () => {
    // 뒤쪽은 UTF-16 두 칸짜리 글자 — code point로 잘라야 한다.
    const name = `${"가".repeat(59)}😀끝`;
    setup({ scenario: scenario([name]) });
    expect(screen.getByRole("status").textContent).toBe(
      `${TITLE(1)}${BODY}스텝: ${"가".repeat(59)}😀…`,
    );
  });

  it("60자 이름은 자르지 않는다", () => {
    setup({ scenario: scenario(["가".repeat(60)]) });
    expect(screen.getByRole("status").textContent).toBe(
      `${TITLE(1)}${BODY}스텝: ${"가".repeat(60)}`,
    );
  });

  it("시나리오를 못 읽으면 알림만 없다", () => {
    setup({ scenario: null });
    expect(screen.queryByRole("status")).toBeNull();
    expect(screen.getAllByRole("radio")).toHaveLength(2);
  });

  it("포트 경고가 먼저다", () => {
    setup({
      value: "per_iteration",
      loadState: open("2560", 600),
      scenario: scenario(["가"]),
    });
    const [port, header] = screen.getAllByRole("status");
    expect(port.textContent).toContain("부하 PC가 먼저 막힐 수 있습니다.");
    expect(header.textContent).toContain("Connection: close");
  });
});

describe("ConnectionModeField 둘을 한 화면에", () => {
  it("라디오 묶음이 서로 섞이지 않는다", async () => {
    function Controlled() {
      const [value, setValue] = useState<ConnectionMode>("reuse");
      return (
        <ConnectionModeField
          value={value}
          onChange={setValue}
          scenario={null}
          loadState={state()}
          mixPlan={null}
          availablePcs={1}
        />
      );
    }
    render(
      <>
        <Controlled />
        <Controlled />
      </>,
    );
    const [first, second] = screen.getAllByRole("radio", { name: FRESH });
    await userEvent.click(first);
    expect(first).toBeChecked();
    expect(second).not.toBeChecked();
    expect(screen.getAllByRole("radio", { name: REUSE })[1]).toBeChecked();
  });
});
