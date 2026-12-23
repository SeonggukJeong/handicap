import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import { Modal } from "../Modal";

function Harness({ onClose = () => {} }: { onClose?: () => void }) {
  const [open, setOpen] = useState(false);
  return (
    <div>
      <button type="button" onClick={() => setOpen(true)}>
        open
      </button>
      <Modal
        open={open}
        onClose={() => {
          setOpen(false);
          onClose();
        }}
        title="본문"
      >
        <p>modal content</p>
      </Modal>
    </div>
  );
}

describe("Modal", () => {
  it("renders nothing until opened, then shows a labelled dialog", async () => {
    const user = userEvent.setup();
    render(<Harness />);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "open" }));
    const dialog = screen.getByRole("dialog", { name: "본문" });
    expect(within(dialog).getByText("modal content")).toBeInTheDocument();
  });

  it("closes on Escape", async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    render(<Harness onClose={onClose} />);
    await user.click(screen.getByRole("button", { name: "open" }));
    await user.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("closes on backdrop click but not on panel click", async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    render(<Harness onClose={onClose} />);
    await user.click(screen.getByRole("button", { name: "open" }));
    // panel click does not close
    await user.click(screen.getByText("modal content"));
    expect(onClose).not.toHaveBeenCalled();
    // explicit close button closes
    await user.click(screen.getByRole("button", { name: "닫기" }));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("restores focus to the trigger after close", async () => {
    const user = userEvent.setup();
    render(<Harness />);
    const trigger = screen.getByRole("button", { name: "open" });
    await user.click(trigger);
    await user.keyboard("{Escape}");
    expect(trigger).toHaveFocus();
  });
});

describe("Modal 위에 Modal", () => {
  function Stacked({
    onOuter,
    onInner,
    innerDismissible = true,
  }: {
    onOuter: () => void;
    onInner: () => void;
    innerDismissible?: boolean;
  }) {
    const [outer, setOuter] = useState(true);
    const [inner, setInner] = useState(false);
    return (
      <>
        <Modal
          open={outer}
          title="바깥"
          onClose={() => {
            onOuter();
            setOuter(false);
          }}
        >
          <button type="button" onClick={() => setInner(true)}>
            지우기
          </button>
        </Modal>
        <Modal
          open={inner}
          title="안"
          dismissible={innerDismissible}
          onClose={() => {
            onInner();
            setInner(false);
          }}
        >
          <button type="button">첫째</button>
          <button type="button">끝</button>
        </Modal>
      </>
    );
  }

  it("escape_closes_only_the_top_modal", async () => {
    const user = userEvent.setup();
    const onOuter = vi.fn();
    const onInner = vi.fn();
    render(<Stacked onOuter={onOuter} onInner={onInner} />);
    await user.click(screen.getByRole("button", { name: "지우기" }));
    expect(screen.getAllByRole("dialog")).toHaveLength(2);
    await user.keyboard("{Escape}");
    expect(onInner).toHaveBeenCalledTimes(1);
    expect(onOuter).not.toHaveBeenCalled();
    expect(screen.getByRole("dialog")).toHaveAccessibleName("바깥");
    expect(screen.getByRole("button", { name: "지우기" })).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(onInner).toHaveBeenCalledTimes(1);
    expect(onOuter).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("위 창을 닫을 수 없는 동안에는 아래 창도 닫히지 않는다", async () => {
    const user = userEvent.setup();
    const onOuter = vi.fn();
    const onInner = vi.fn();
    render(<Stacked onOuter={onOuter} onInner={onInner} innerDismissible={false} />);
    await user.click(screen.getByRole("button", { name: "지우기" }));
    await user.keyboard("{Escape}");
    expect(onInner).not.toHaveBeenCalled();
    expect(onOuter).not.toHaveBeenCalled();
    expect(screen.getAllByRole("dialog")).toHaveLength(2);
  });

  it("Tab은 위 창 안에서만 돈다", async () => {
    const user = userEvent.setup();
    render(<Stacked onOuter={() => {}} onInner={() => {}} />);
    await user.click(screen.getByRole("button", { name: "지우기" }));
    const inner = within(screen.getByRole("dialog", { name: "안" }));
    inner.getByRole("button", { name: "끝" }).focus();
    await user.tab();
    expect(inner.getByRole("button", { name: "닫기" })).toHaveFocus();
    await user.tab({ shift: true });
    expect(inner.getByRole("button", { name: "끝" })).toHaveFocus();
  });

  it.each([
    ["창을 연 직후", () => {}],
    ["초점이 창 밖으로 빠진 뒤", () => (document.activeElement as HTMLElement).blur()],
  ])("%s에 Tab을 눌러도 위 창 안에 남는다", async (_when, lose) => {
    const user = userEvent.setup();
    render(<Stacked onOuter={() => {}} onInner={() => {}} />);
    await user.click(screen.getByRole("button", { name: "지우기" }));
    const dialog = screen.getByRole("dialog", { name: "안" });
    const inner = within(dialog);
    expect(dialog).toHaveFocus();
    lose();
    await user.tab({ shift: true });
    expect(inner.getByRole("button", { name: "끝" })).toHaveFocus();
    dialog.focus();
    lose();
    await user.tab();
    expect(inner.getByRole("button", { name: "닫기" })).toHaveFocus();
  });

  it.each([
    ["textarea", <textarea key="x" disabled />],
    ["input", <input key="x" disabled />],
    ["select", <select key="x" disabled />],
  ])("마지막 칸이 비활성 %s이면 Shift+Tab은 그 앞의 칸으로 간다", async (_tag, field) => {
    const user = userEvent.setup();
    render(
      <Modal open title="t" onClose={() => {}}>
        <button type="button">끝</button>
        {field}
      </Modal>,
    );
    screen.getByRole("button", { name: "닫기" }).focus();
    await user.tab({ shift: true });
    expect(screen.getByRole("button", { name: "끝" })).toHaveFocus();
    await user.tab();
    expect(screen.getByRole("button", { name: "닫기" })).toHaveFocus();
  });

  it("아래 창이 먼저 닫혀도 위 창은 Esc로 닫힌다", async () => {
    const user = userEvent.setup();
    const onA = vi.fn();
    const onB = vi.fn();
    const two = (a: boolean, b: boolean) => (
      <>
        <Modal open={a} title="A" onClose={onA}>
          <p>a</p>
        </Modal>
        <Modal open={b} title="B" onClose={onB}>
          <p>b</p>
        </Modal>
      </>
    );
    const { rerender } = render(two(true, false));
    rerender(two(true, true));
    rerender(two(false, true));
    await user.keyboard("{Escape}");
    expect(onB).toHaveBeenCalledTimes(1);
    expect(onA).not.toHaveBeenCalled();
  });

  it("창 하나: dismissible={false}면 Esc로 닫히지 않는다", async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    render(
      <Modal open title="t" onClose={onClose} dismissible={false}>
        <p>c</p>
      </Modal>,
    );
    await user.keyboard("{Escape}");
    expect(onClose).not.toHaveBeenCalled();
  });
});

describe("Modal restoreFocusTo·size md", () => {
  it("restoreFocusTo가 요소를 주면 닫은 뒤 그 요소에 초점", async () => {
    const user = userEvent.setup();
    function H() {
      const [open, setOpen] = useState(false);
      return (
        <div>
          <button type="button" onClick={() => setOpen(true)}>
            open
          </button>
          <button type="button">other</button>
          <Modal
            open={open}
            onClose={() => setOpen(false)}
            title="t"
            restoreFocusTo={() => screen.getByRole("button", { name: "other" })}
          >
            <p>c</p>
          </Modal>
        </div>
      );
    }
    render(<H />);
    await user.click(screen.getByRole("button", { name: "open" }));
    await user.keyboard("{Escape}");
    expect(screen.getByRole("button", { name: "other" })).toHaveFocus();
  });

  it("restoreFocusTo가 null이면 기존 동작", async () => {
    const user = userEvent.setup();
    function H() {
      const [open, setOpen] = useState(false);
      return (
        <div>
          <button type="button" onClick={() => setOpen(true)}>
            open
          </button>
          <Modal open={open} onClose={() => setOpen(false)} title="t" restoreFocusTo={() => null}>
            <p>c</p>
          </Modal>
        </div>
      );
    }
    render(<H />);
    const trigger = screen.getByRole("button", { name: "open" });
    await user.click(trigger);
    await user.keyboard("{Escape}");
    expect(trigger).toHaveFocus();
  });

  it("restoreFocusTo는 창을 연 요소를 받는다", async () => {
    const user = userEvent.setup();
    const restoreFocusTo = vi.fn(() => null);
    function H() {
      const [open, setOpen] = useState(false);
      return (
        <>
          <button type="button" onClick={() => setOpen(true)}>
            open
          </button>
          <Modal
            open={open}
            onClose={() => setOpen(false)}
            title="t"
            restoreFocusTo={restoreFocusTo}
          >
            <p>c</p>
          </Modal>
        </>
      );
    }
    render(<H />);
    const trigger = screen.getByRole("button", { name: "open" });
    await user.click(trigger);
    await user.keyboard("{Escape}");
    expect(restoreFocusTo).toHaveBeenCalledWith(trigger);
  });

  it("size md는 max-w-xl", async () => {
    render(
      <Modal open onClose={() => {}} title="t" size="md">
        <p>c</p>
      </Modal>,
    );
    expect(screen.getByRole("dialog").className).toContain("max-w-xl");
  });
});
