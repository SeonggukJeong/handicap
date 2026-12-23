import { useEffect, useRef, type ReactNode } from "react";
import { createPortal } from "react-dom";

/** 열린 창들, 연 순서대로. 키는 맨 뒤(맨 위에 보이는) 창만 받는다. */
const openModals: symbol[] = [];

/**
 * Accessible modal dialog: portal into document.body, Escape + backdrop-click to
 * close, focus trap, and focus restore to the previously-focused element.
 * `onClose` is held in a ref so the open-effect runs only on `open` toggles
 * (no re-subscribe / focus jump on every parent render).
 */
export function Modal({
  open,
  onClose,
  title,
  size,
  dismissible = true,
  restoreFocusTo,
  children,
}: {
  open: boolean;
  onClose: () => void;
  title: string;
  /** "sm" = 입력 한 칸짜리 작은 창(폭 28rem), "md" = 카드·표가 든 창(폭 36rem). 없으면 기존 폭. */
  size?: "sm" | "md";
  /** false면 Escape·바깥 클릭·✕로 닫히지 않는다(✕는 비활성). 처리 중인 창에 쓴다. */
  dismissible?: boolean;
  /** 닫을 때 초점을 돌려줄 요소. null이거나 없으면 열기 직전 초점 요소(`opener`)로. */
  restoreFocusTo?: (opener: HTMLElement | null) => HTMLElement | null;
  children: ReactNode;
}) {
  const panelRef = useRef<HTMLDivElement>(null);
  const onCloseRef = useRef(onClose);
  const dismissibleRef = useRef(dismissible);
  const restoreFocusToRef = useRef(restoreFocusTo);
  useEffect(() => {
    restoreFocusToRef.current = restoreFocusTo;
    onCloseRef.current = onClose;
    dismissibleRef.current = dismissible;
  });
  const dismiss = () => {
    if (dismissible) onClose();
  };

  useEffect(() => {
    if (!open) return;
    const previouslyFocused = document.activeElement as HTMLElement | null;
    const panel = panelRef.current;
    panel?.focus();
    const self = Symbol();
    openModals.push(self);

    function onKeyDown(e: KeyboardEvent) {
      if (openModals[openModals.length - 1] !== self) return;
      if (e.key === "Escape") {
        e.stopPropagation();
        if (dismissibleRef.current) onCloseRef.current();
        return;
      }
      if (e.key === "Tab" && panel) {
        const focusable = panel.querySelectorAll<HTMLElement>(
          'a[href], button:not([disabled]), textarea:not([disabled]), input:not([disabled]), select:not([disabled]), [tabindex]:not([tabindex="-1"])',
        );
        if (focusable.length === 0) return;
        const first = focusable[0];
        const last = focusable[focusable.length - 1];
        const active = document.activeElement;
        const outside = !panel.contains(active);
        // 연 직후에는 초점이 창 자체에 있다. 거기서 앞으로 가면 브라우저가 창 안 첫 칸으로 보낸다.
        if (e.shiftKey && (outside || active === panel || active === first)) {
          e.preventDefault();
          last.focus();
        } else if (!e.shiftKey && (outside || active === last)) {
          e.preventDefault();
          first.focus();
        }
      }
    }
    document.addEventListener("keydown", onKeyDown, true);
    return () => {
      document.removeEventListener("keydown", onKeyDown, true);
      openModals.splice(openModals.indexOf(self), 1);
      const target = restoreFocusToRef.current?.(previouslyFocused) ?? previouslyFocused;
      target?.focus?.();
    };
  }, [open]);

  if (!open) return null;

  return createPortal(
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4"
      onClick={dismiss}
    >
      <div
        ref={panelRef}
        role="dialog"
        aria-modal="true"
        aria-label={title}
        tabIndex={-1}
        onClick={(e) => e.stopPropagation()}
        className={`flex max-h-[85vh] w-full ${size === "sm" ? "max-w-md" : size === "md" ? "max-w-xl" : "max-w-3xl"} flex-col rounded-lg bg-white shadow-xl outline-none`}
      >
        <div className="flex items-center justify-between border-b border-slate-200 px-4 py-3">
          <h2 className="text-base font-semibold">{title}</h2>
          <button
            type="button"
            onClick={dismiss}
            disabled={!dismissible}
            aria-label="닫기"
            className="rounded px-2 py-1 text-slate-500 hover:bg-slate-100 disabled:cursor-not-allowed disabled:text-slate-300 disabled:hover:bg-transparent"
          >
            ✕
          </button>
        </div>
        <div className="flex min-h-0 flex-1 flex-col overflow-auto p-4">{children}</div>
      </div>
    </div>,
    document.body,
  );
}
