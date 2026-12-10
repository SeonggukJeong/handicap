// 인쇄 화면을 Chromium으로 열어 글자와 표 구조만 떠 온다(판단은 dom.mjs). 루프백이 아닌 요청은 막는다.
import { chromium } from "playwright";
import { toScreen } from "./dom.mjs";

/** base의 출처(스킴·호스트·포트)만 열고, data:·blob:·about:은 그대로 둔다. */
export function allowedBy(base) {
  const origin = new URL(base).origin;
  return (url) => {
    try {
      const u = new URL(url);
      if (u.protocol === "data:" || u.protocol === "blob:" || u.protocol === "about:") return true;
      return u.protocol === "http:" && u.origin === origin;
    } catch {
      return false;
    }
  };
}

/** 브라우저 안에서 돈다: 판단 없이 실제 쪽(.p-page) 안의 글자·표 구조만 읽는다. 숨은 측정 시트는 .p-page 밖이라 닿지 않는다. */
function liftRawScreen() {
  const text = (el) => (el?.textContent ?? "").replace(/\s+/g, " ").trim();
  const own = (el, drop) => {
    const copy = el.cloneNode(true);
    for (const d of copy.querySelectorAll(drop)) d.remove();
    return text(copy);
  };
  const pages = [...document.querySelectorAll(".p-doc .p-page")];
  const rawCell = (el) => ({
    text: text(el),
    small: [...el.querySelectorAll("small")].map(text),
    rowSpan: el.rowSpan,
    colSpan: el.colSpan,
    cls: el.className,
    nameText: el.querySelector(".p-name") ? text(el.querySelector(".p-name")) : null,
  });
  const rows = (parts) => parts.flatMap((p) => [...p.rows]).map((tr) => [...tr.cells].map(rawCell));

  const meta = [];
  const kpis = [];
  const summary = [];
  let vbox = null;
  const sections = [];
  let current = null;
  let tableSeen = false;
  const NOTE = ".p-note, .p-stats-note, .p-setup-kinds, .p-setup-lead, .p-callout, .p-legend";

  for (const page of pages) {
    for (const el of page.querySelectorAll(".p-meta > div, .p-meta-basis > div")) {
      const label = el.querySelector(":scope > span");
      if (label === null) continue;
      const valueEl = el.querySelector(":scope > .p-meta-basis-value");
      meta.push({ label: text(label), value: valueEl ? text(valueEl) : own(el, ":scope > span") });
    }
    const big = page.querySelector(".p-vbox-big");
    if (big !== null && vbox === null) vbox = { big: text(big), sub: text(page.querySelector(".p-vbox-sub")) };
    for (const li of page.querySelectorAll(".p-summary ol > li")) summary.push(text(li));
    for (const k of page.querySelectorAll(".p-kpi")) {
      const valueEl = k.querySelector(".p-kpi-value");
      kpis.push({
        label: text(k.querySelector(".p-kpi-label")),
        value: own(valueEl, "small"),
        unit: text(valueEl.querySelector("small")),
        explain: text(k.querySelector(".p-kpi-explain")),
        target: text(k.querySelector(".p-kpi-target")),
      });
    }
    for (const el of page.querySelectorAll("h2.p-h2, table.p-table, " + NOTE)) {
      if (el.tagName === "H2") {
        current = { title: text(el), lead: [], table: null, notes: [] };
        tableSeen = false;
        sections.push(current);
      } else if (el.tagName === "TABLE") {
        if (current === null) continue;
        const table = { cls: el.className, head: rows(el.tHead ? [el.tHead] : []), body: rows([...el.tBodies]) };
        if (current.table !== null) {
          current = { title: current.title, lead: [], table: null, notes: [] };
          sections.push(current);
        }
        current.table = table;
        tableSeen = true;
      } else if (current !== null && !el.closest("table")) {
        if (el.classList.contains("p-note")) {
          const lines = [...el.querySelectorAll(":scope > div")];
          for (const line of lines.length > 0 ? lines : [el]) (tableSeen ? current.notes : current.lead).push(text(line));
        } else if (!el.querySelector(NOTE)) {
          (tableSeen ? current.notes : current.lead).push(text(el));
        }
      }
    }
  }
  return { meta, vbox, kpis, summary, sections };
}

export async function openBrowser(base) {
  const allowed = allowedBy(base);
  // 신호는 withCleanup만 받는다: Playwright가 제 처리기로 먼저 process.exit하면 내리기가 끝나지 않는다.
  // chromiumSandbox: true가 아니면 Playwright가 --no-sandbox를 붙인다.
  const browser = await chromium.launch({ chromiumSandbox: true, handleSIGINT: false, handleSIGTERM: false, handleSIGHUP: false });
  const context = await browser.newContext({ serviceWorkers: "block", acceptDownloads: false });
  await context.route("**/*", (route) => (allowed(route.request().url()) ? route.continue() : route.abort()));
  await context.routeWebSocket(/.*/, (ws) => {
    if (allowed(ws.url().replace(/^ws:/, "http:"))) ws.connectToServer();
    else void ws.close();
  });
  return {
    async readScreen(url, timeoutMs = 30000) {
      let page = null;
      try {
        page = await context.newPage();
        await page.goto(url);
        // RunPrintPage는 불러오기 실패일 때만 role="alert"를 그린다(.p-doc 밖): 그때는 시간을 다 기다리지 않는다.
        const ready = page.waitForSelector('[data-layout-ready="true"]', { timeout: timeoutMs }).then(() => true);
        const failed = page.waitForSelector('[role="alert"]:not(.p-doc *)', { timeout: timeoutMs }).then(() => false);
        ready.catch(() => {});
        failed.catch(() => {});
        if (!(await Promise.any([ready, failed]))) return null;
        return toScreen(await page.evaluate(liftRawScreen));
      } catch {
        return null;
      } finally {
        await page?.close().catch(() => {});
      }
    },
    async close() {
      await context.close().catch(() => {});
      await browser.close();
    },
  };
}
