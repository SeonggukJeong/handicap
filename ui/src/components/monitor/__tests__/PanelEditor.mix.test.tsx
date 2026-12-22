import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { PanelEditor } from "../PanelEditor";
import { newPanel, type CheckGroup } from "../../../api/monitors";
import type { Scenario } from "../../../api/schemas";
import { ko } from "../../../i18n/ko";

const http = `{ id: "01HX0000000000000000000091", name: s, type: http, request: { method: GET, url: /s } }`;
const scenario = (yaml: string): Scenario => ({
  id: "sc",
  name: "s",
  yaml,
  version: 1,
  created_at: 0,
  updated_at: 0,
  group: null,
});
const MIXED = scenario(`version: 1
name: m
steps:
  - { id: "01HX0000000000000000000090", name: mix, type: mix, flows: [{ name: a, steps: [${http}] }] }
`);
const PLAIN = scenario(`version: 1
name: m
steps:
  - ${http}
`);

const group: CheckGroup = {
  id: "g",
  scenario_id: "sc",
  environment_id: null,
  interval_seconds: 10,
};

function show(s: Scenario, grouped: boolean, onChange = vi.fn()) {
  const panel = { ...newPanel(), scenario_id: grouped ? "" : "sc" };
  render(
    <PanelEditor
      panel={panel}
      index={0}
      scenarios={[s]}
      environments={[]}
      scenarioError={false}
      canRemove={false}
      expanded
      onToggle={() => {}}
      onChange={onChange}
      onRemove={() => {}}
      group={grouped ? group : undefined}
    />,
  );
}

describe("PanelEditor 흐름 나누기 안내", () => {
  it.each([
    ["칸", false],
    ["묶음", true],
  ])("%s: 흐름 나누기가 있으면 안내가 보인다", (_, grouped) => {
    show(MIXED, grouped);
    expect(screen.getByText(ko.monitor.mixScenarioNote)).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: ko.monitor.panelTitle })).toBeEnabled();
  });

  it.each([
    ["칸", false],
    ["묶음", true],
  ])("%s: 흐름 나누기가 없으면 안내가 없다", (_, grouped) => {
    show(PLAIN, grouped);
    expect(screen.queryByText(ko.monitor.mixScenarioNote)).not.toBeInTheDocument();
  });
});
