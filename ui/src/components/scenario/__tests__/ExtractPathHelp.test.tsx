import { describe, expect, it } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { readFileSync } from "node:fs";
import nodePath from "node:path";
import { ExtractPathHelp } from "../ExtractPathHelp";
import { checkExtractPath } from "../../../scenario/extractPath";
import { ko } from "../../../i18n/ko";

const shared: { cases: [string, string][] } = JSON.parse(
  readFileSync(
    nodePath.resolve(__dirname, "../../../../../testdata/extract_path_cases.json"),
    "utf8",
  ),
);

const help = ko.editor.extractPathHelp;
const examples = help.rows.flatMap((r) => r.examples);
const toggle = () => screen.getByRole("button", { name: help.title });
/** 백틱은 `CodeText`가 <code>로 바꾸므로 화면 글에는 없다. */
const plain = (s: string) => s.replaceAll("`", "");

describe("ExtractPathHelp (JSON 경로 쓰는 법)", () => {
  it("접힌 채 시작하고, 누르면 펼치고, 다시 누르면 닫는다", async () => {
    const user = userEvent.setup();
    const { container } = render(<ExtractPathHelp />);
    expect(toggle()).toHaveAttribute("aria-expanded", "false");
    expect(container).not.toHaveTextContent("$.data.token");
    expect(screen.queryByRole("list")).toBeNull();

    await user.click(toggle());
    expect(toggle()).toHaveAttribute("aria-expanded", "true");
    expect(container).toHaveTextContent(help.lead);
    for (const row of help.rows) expect(container).toHaveTextContent(plain(row.label));
    expect([...container.querySelectorAll("code")].map((c) => c.textContent)).toEqual(
      expect.arrayContaining(help.rows.map((r) => r.examples.join(" · "))),
    );
    expect(container).toHaveTextContent(help.cannotTitle);
    expect(screen.getAllByRole("listitem").map((li) => li.textContent)).toEqual(
      help.cannot.map(plain),
    );
    expect(help.cannot).toHaveLength(4);
    expect(container).toHaveTextContent(help.regex);
    expect(container.textContent).not.toContain("`");

    await user.click(toggle());
    expect(toggle()).toHaveAttribute("aria-expanded", "false");
    expect(container).not.toHaveTextContent("$.data.token");
  });

  it("예 9개는 모두 공용 목록에서 「됨」이고 화면 검사기도 「됨」이다", () => {
    expect(examples).toHaveLength(9);
    for (const path of examples) {
      expect(shared.cases).toContainEqual([path, "ok"]);
      expect(checkExtractPath(path)).toEqual({ kind: "ok" });
    }
  });
});
