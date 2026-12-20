// Memory: opens and closes screens, dialogs and note windows hundreds of
// times and fails if memory keeps growing. Measured through the browser's
// DevTools protocol after forcing garbage collection:
//   - JS heap in use
//   - DOM nodes (detached ones included, which is how leaked views show up)
//   - event listeners (left-behind listeners are the most common UI leak)
// Each scenario warms up first (caches fill, code loads), then is measured
// at three checkpoints. Growth across them beyond the slack is a failure.
import { appPage, ok } from "./lib/harness.mjs";

const ROUNDS = Number(process.env.E2E_MEMORY_ROUNDS ?? 30); // per checkpoint
const WARMUP = 10;
const LIMITS = { heapMB: 3, nodes: 600, listeners: 60 };

async function counters(p, cdp) {
  for (let i = 0; i < 3; i++) await cdp.send("HeapProfiler.collectGarbage");
  const heap = await cdp.send("Runtime.getHeapUsage");
  const dom = await cdp.send("Memory.getDOMCounters");
  return { heap: heap.usedSize, nodes: dom.nodes, listeners: dom.jsEventListeners, documents: dom.documents };
}

const settle = (p) => p.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(r, 30)))));
const go = async (p, route) => {
  await p.evaluate((r) => window.__nav.getState().go(r), route);
  await settle(p);
};
const escape = async (p, times = 1) => {
  for (let i = 0; i < times; i++) await p.keyboard.press("Escape");
  await settle(p);
};

const SCENARIOS = [
  {
    name: "Screens",
    desc: "Visits Today, the board, the task list, Inbox, Parking lot, History, Notes, a project's overview, board, epics and releases, and a task page, over and over.",
    per: 12,
    async round(p) {
      for (const r of [
        { name: "today" },
        { name: "board" },
        { name: "list" },
        { name: "inbox" },
        { name: "parking" },
        { name: "history" },
        { name: "notes" },
        { name: "project", id: "p1", view: "overview" },
        { name: "project", id: "p1", view: "board" },
        { name: "project", id: "p1", view: "epics" },
        { name: "project", id: "p1", view: "releases" },
        { name: "ticket", id: "t101" },
      ])
        await go(p, r);
    },
  },
  {
    name: "Dialogs and popovers",
    desc: "Opens and closes New task, New project with its colour popover, search, keyboard shortcuts and Settings.",
    per: 5,
    async before(p) {
      await go(p, { name: "today" });
    },
    async round(p) {
      await p.getByRole("button", { name: "New task" }).click();
      await settle(p);
      await escape(p);
      await p.getByRole("button", { name: "Create project" }).click();
      await settle(p);
      await p.getByLabel("Pick any colour").click();
      await settle(p);
      await escape(p, 2);
      await p.getByRole("button", { name: "Search tasks and ideas" }).click();
      await p.locator("input[aria-label=Search]").fill("rate");
      await settle(p);
      await escape(p);
      await p.keyboard.press("?");
      await settle(p);
      await escape(p);
      await p.locator("[aria-label=Workspace]").getByRole("button", { name: /Sam/ }).click();
      await p.getByRole("menuitem", { name: /Settings/ }).click();
      await settle(p);
      await escape(p);
    },
  },
  {
    name: "Note window",
    desc: "In a sticky-note window: opens the note options and colour popover, closes them, and types and clears text.",
    per: 3,
    page: { search: "?window=note&id=n1", wait: "[contenteditable=true], textarea" },
    async round(p) {
      await p.getByRole("button", { name: "Note options" }).first().click();
      await settle(p);
      await p.getByLabel("Pick any colour").click();
      await settle(p);
      await escape(p, 2);
      const box = p.locator("[contenteditable=true], textarea").first();
      await box.click();
      await p.keyboard.type(" more");
      for (let i = 0; i < 5; i++) await p.keyboard.press("Backspace");
      await settle(p);
    },
  },
];

const mb = (b) => (b / 1024 / 1024).toFixed(2);

export default async function memory(R, ctx) {
  R.suite(
    "Memory (frontend)",
    `Each scenario: ${WARMUP} warm-up rounds, then ${ROUNDS} rounds between each of three checkpoints. Fails if, after garbage collection, the JS heap grows over ${LIMITS.heapMB} MB, DOM nodes over ${LIMITS.nodes} or event listeners over ${LIMITS.listeners}, or if the heap grows steadily in both halves.`,
  );
  for (const s of SCENARIOS) {
    const p = await appPage(ctx, s.page ?? {});
    await R.test(
      s.name,
      `${s.desc} ${WARMUP + 3 * ROUNDS} rounds, about ${(WARMUP + 3 * ROUNDS) * s.per} opens.`,
      async (t) => {
        const cdp = await ctx.newCDPSession(p);
        await s.before?.(p);
        for (let i = 0; i < WARMUP; i++) await s.round(p);
        const points = [];
        for (let c = 0; c < 3; c++) {
          for (let i = 0; i < ROUNDS; i++) await s.round(p);
          points.push(await counters(p, cdp));
        }
        const [a, b, c] = points;
        t.note(
          points
            .map((x, i) => `checkpoint ${i + 1}: heap ${mb(x.heap)} MB · ${x.nodes} DOM nodes · ${x.listeners} listeners · ${x.documents} documents`)
            .join("\n"),
        );
        await t.shot("After the last round");
        ok(p.errors.length === 0, p.errors.slice(0, 3).join(" | "));
        const grew = { heap: c.heap - a.heap, nodes: c.nodes - a.nodes, listeners: c.listeners - a.listeners };
        const problems = [];
        if (grew.heap > LIMITS.heapMB * 1024 * 1024) problems.push(`JS heap grew ${mb(grew.heap)} MB`);
        if (b.heap - a.heap > 512 * 1024 && c.heap - b.heap > 512 * 1024)
          problems.push(`JS heap keeps growing (+${mb(b.heap - a.heap)} MB, then +${mb(c.heap - b.heap)} MB)`);
        if (grew.nodes > LIMITS.nodes) problems.push(`${grew.nodes} more DOM nodes (views not released)`);
        if (grew.listeners > LIMITS.listeners) problems.push(`${grew.listeners} more event listeners (left behind on close)`);
        ok(problems.length === 0, problems.join("; "));
      },
      p,
    );
    await p.close();
  }
}
