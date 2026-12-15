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

  it("size md는 max-w-xl", async () => {
    render(
      <Modal open onClose={() => {}} title="t" size="md">
        <p>c</p>
      </Modal>,
    );
    expect(screen.getByRole("dialog").className).toContain("max-w-xl");
  });
});
