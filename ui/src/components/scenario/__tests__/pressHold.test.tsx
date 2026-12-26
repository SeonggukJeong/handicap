import { describe, expect, it } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { useWhenReleased } from "../pressHold";

function Probe({ value }: { value: string }) {
  return (
    <>
      <output>{useWhenReleased(value)}</output>
      <input aria-label="칸" />
    </>
  );
}

const shown = () => screen.getByRole("status").textContent;

/** 「앞」을 그린 뒤 `press`를 하고 「뒤」로 다시 그린다. */
function draw(press: () => void) {
  const view = render(<Probe value="앞" />);
  press();
  view.rerender(<Probe value="뒤" />);
  return view;
}

const pressLeft = () => fireEvent.mouseDown(window);

describe("useWhenReleased", () => {
  it("누르지 않았으면 바로 바뀐다", () => {
    draw(() => {});
    expect(shown()).toBe("뒤");
  });

  it("왼쪽 단추를 누르는 동안 앞 값이고, 뗀 뒤 클릭이 처리되고 나서 새 값이다", async () => {
    draw(pressLeft);
    expect(shown()).toBe("앞");
    fireEvent.mouseUp(window);
    fireEvent.click(window);
    expect(shown()).toBe("앞");
    await waitFor(() => expect(shown()).toBe("뒤"));
  });

  it("오른쪽 단추로는 붙잡지 않는다", () => {
    draw(() => fireEvent.mouseDown(window, { button: 2 }));
    expect(shown()).toBe("뒤");
  });

  it.each([
    ["dragend", () => fireEvent.dragEnd(window)],
    ["contextmenu", () => fireEvent.contextMenu(window)],
    ["keydown", () => fireEvent.keyDown(screen.getByLabelText("칸"), { key: "Tab" })],
    ["window blur", () => fireEvent.blur(window)],
    ["단추가 눌리지 않은 mousemove", () => fireEvent.mouseMove(window, { buttons: 0 })],
  ])("mouseup 없이 %s에서 풀린다", (_name, release) => {
    draw(pressLeft);
    expect(shown()).toBe("앞");
    release();
    expect(shown()).toBe("뒤");
  });

  it("칸의 blur와 누른 채 움직이기로는 풀리지 않는다", () => {
    draw(pressLeft);
    fireEvent.blur(screen.getByLabelText("칸"));
    fireEvent.mouseMove(window, { buttons: 1 });
    expect(shown()).toBe("앞");
  });

  it("떼자마자 다시 누르면 앞서 뗀 것으로 풀리지 않는다", async () => {
    draw(pressLeft);
    fireEvent.mouseUp(window);
    fireEvent.mouseDown(window);
    await new Promise((r) => setTimeout(r, 10));
    expect(shown()).toBe("앞");
  });

  it("누른 채 사라졌다가 새로 그려지면 붙잡지 않은 상태다", () => {
    draw(pressLeft).unmount();
    draw(() => {});
    expect(shown()).toBe("뒤");
  });
});
