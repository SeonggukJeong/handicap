import type { KeyboardCoordinateGetter } from "@dnd-kit/core";
import { bandChildren, findParentBand } from "../../scenario/dropRules";
import type { Step } from "../../scenario/model";

type Box = { top: number; height: number };

/** 끄는 줄이 이 형제 자리로 가면 윗변이 오는 곳. 아래 형제를 넘으면 그 형제의 아래 끝에 맞춰 놓인다.
 *  흐름 나누기 카드는 미리보기보다 훨씬 높아, 중심끼리 견주면 제자리에서도 이웃 줄이 더 가깝다. */
export function landingTop(own: Box, sibling: Box): number {
  return sibling.top > own.top ? sibling.top + sibling.height - own.height : sibling.top;
}

/** 위·아래 화살표 한 번에 형제 한 칸. 카드나 펼친 컨테이너의 안쪽 줄에는 서지 않는다. */
export function siblingCoordinates(
  steps: ReadonlyArray<Step>,
  setup: ReadonlyArray<Step>,
): KeyboardCoordinateGetter {
  return (event, { active, currentCoordinates, context }) => {
    if (!event.code.startsWith("Arrow")) return undefined;
    event.preventDefault();
    const by = event.code === "ArrowDown" ? 1 : event.code === "ArrowUp" ? -1 : 0;
    const band = findParentBand(steps, active as string, setup);
    if (by === 0 || band === null) return undefined;
    const ids = (bandChildren(steps, band, setup) ?? []).map((s) => s.id);
    const at = ids.indexOf((context.over?.id ?? active) as string);
    const own = context.droppableRects.get(active);
    const next = at === -1 ? undefined : context.droppableRects.get(ids[at + by]);
    return own && next ? { x: currentCoordinates.x, y: landingTop(own, next) } : undefined;
  };
}
