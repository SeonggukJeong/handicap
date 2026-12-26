import { useLayoutEffect, useRef, useSyncExternalStore } from "react";

// 마우스 왼쪽 단추를 누르고 있는 동안 화면의 높이가 바뀌면 누르던 단추가 밀려 클릭이 빗나간다.
// 누르는 동안에는 앞서 그린 값을 그대로 두고, 뗀 뒤 클릭이 처리되고 나서 새 값을 그린다.

let held = false;
let releaseTimer: ReturnType<typeof setTimeout> | undefined;
const subscribers = new Set<() => void>();

function setHeld(next: boolean): void {
  clearTimeout(releaseTimer);
  if (held === next) return;
  held = next;
  subscribers.forEach((notify) => notify());
}

const release = () => setHeld(false);

const onMouseDown = (e: MouseEvent) => {
  if (e.button === 0) setHeld(true);
};

// 같은 차례의 `click`이 먼저 처리되게 다음 차례에 푼다.
const onMouseUp = (e: MouseEvent) => {
  if (e.button !== 0) return;
  clearTimeout(releaseTimer);
  releaseTimer = setTimeout(release, 0);
};

// 창 밖에서 떼면 `mouseup`이 오지 않는다.
const onMouseMove = (e: MouseEvent) => {
  if ((e.buttons & 1) === 0) release();
};

function listen(): void {
  window.addEventListener("mousedown", onMouseDown, true);
  window.addEventListener("mouseup", onMouseUp, true);
  window.addEventListener("mousemove", onMouseMove, true);
  // `mouseup`을 받지 못했어도 키보드를 쓰면 바로 바뀐다.
  window.addEventListener("keydown", release, true);
  window.addEventListener("dragend", release, true);
  window.addEventListener("contextmenu", release, true);
  // capture로 걸면 칸 하나하나의 blur도 여기로 온다. 창 자신의 blur만 받는다.
  window.addEventListener("blur", release);
}

function unlisten(): void {
  window.removeEventListener("mousedown", onMouseDown, true);
  window.removeEventListener("mouseup", onMouseUp, true);
  window.removeEventListener("mousemove", onMouseMove, true);
  window.removeEventListener("keydown", release, true);
  window.removeEventListener("dragend", release, true);
  window.removeEventListener("contextmenu", release, true);
  window.removeEventListener("blur", release);
}

function subscribe(notify: () => void): () => void {
  if (subscribers.size === 0) listen();
  subscribers.add(notify);
  return () => {
    subscribers.delete(notify);
    if (subscribers.size > 0) return;
    unlisten();
    setHeld(false);
  };
}

const isHeld = () => held;

/** 마우스 왼쪽 단추를 누르는 동안에는 누르기 직전에 그린 값, 아니면 `value`. */
export function useWhenReleased<T>(value: T): T {
  const holding = useSyncExternalStore(subscribe, isHeld);
  const drawn = useRef(value);
  useLayoutEffect(() => {
    if (!holding) drawn.current = value;
  });
  return holding ? drawn.current : value;
}
