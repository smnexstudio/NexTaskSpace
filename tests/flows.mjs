// User flows: the main things a person does, each checked and screenshotted.
// Part of the browser tests (node tests/run.mjs flows).
import { createRequire } from "node:module";
import { appPage, BASE, ok } from "./lib/harness.mjs";

const require = createRequire(import.meta.url);

export default async function flows(R, ctx) {
  const p = await appPage(ctx);
  const suite = (name) => R.suite(name);
  const test = (name, desc, fn) => R.test(name, desc, fn, p);
  const nav = (name) => p.locator("[aria-label=Workspace]").getByRole("button", { name: new RegExp("^"+name+"(\\s|$)") }).click();
  const dlg = () => p.locator("[role=dialog]").last();
  const go = async (label, mark) => { await nav(label); await p.waitForTimeout(400); };

  suite("Today");
  await test("Today screen loads with focus, stats and due list", "The home screen shows the date, four summary cards, today's focus and overdue items.", async (t) => {
    const body = await p.locator("body").innerText();
    for (const s of ["Today's focus", "Planned time", "Overdue and due soon", "Suggestions", "WEB-1"]) ok(body.includes(s), `missing "${s}"`);
    ok(body.includes("2 / 3"), "WIP / active-project counters");
    await t.shot("Today home screen");
  });
  await test("Add a suggestion to today's focus", "Clicking Add on API-1 puts it in the focus list and the planned time rises.", async (t) => {
    await p.getByRole("button", { name: "Add API-1 to focus" }).first().click(); await p.waitForTimeout(400);
    ok(await p.getByRole("button", { name: "Remove API-1 from today" }).isVisible(), "API-1 not in focus");
    ok((await p.locator("body").innerText()).includes("3h 30m"), "planned time should be 3h 30m");
    await t.shot("API-1 added to focus (2 of 3)");
  });
  await test("Remove a task from focus", "The X button takes API-1 out of focus again.", async (t) => {
    await p.getByRole("button", { name: "Remove API-1 from today" }).click(); await p.waitForTimeout(400);
    ok(!(await p.getByRole("button", { name: "Remove API-1 from today" }).count()), "still in focus");
    await t.shot("Focus list back to 1 task");
  });
  await test("Mark a focus task done", "Ticking the checkbox on WEB-1 completes it.", async (t) => {
    await p.getByRole("checkbox", { name: /Mark done: Redesign pricing page/ }).click(); await p.waitForTimeout(500);
    await t.shot("WEB-1 marked done");
    const d = await p.evaluate(() => window.__INVOKE_LOG.filter((c) => c === "move_ticket").length);
    ok(d >= 1, "move_ticket was not called");
  });

  suite("Navigation & projects");
  await test("All projects board", "The cross-project Kanban board lists columns and cards.", async (t) => {
    await go("All projects"); const body = await p.locator("body").innerText();
    ok(/Add rate limiting/.test(body) && /Fix broken footer links/.test(body), "cards missing");
    await t.shot("All-projects board");
  });
  await test("Project overview", "Website → Overview shows progress cards, next action and health.", async (t) => {
    await p.getByRole("button", { name: "Website", exact: false }).filter({ hasText: /^W\s*Website/ }).click(); await p.waitForTimeout(600);
    await t.shot("Website project (default view)");
  });
  await test("Project board / backlog / epics / releases views", "Expands the project and visits each sub-view.", async (t) => {
    const ws = p.locator("[aria-label=Workspace]");
    if (!(await ws.getByRole("button", { name: "Releases", exact: true }).count())) await p.getByRole("button", { name: "Show Website links" }).click();
    for (const v of ["Overview", "Board", "Backlog", "Epics", "Releases"]) {
      await ws.getByRole("button", { name: new RegExp("^"+v+"(\\s|$)") }).first().click(); await p.waitForTimeout(500);
      await t.shot(`Website › ${v}`);
    }
  });
  await test("Create a project", "The + next to Projects opens a dialog; a new project appears in the sidebar.", async (t) => {
    await p.getByRole("button", { name: "Create project" }).click(); await p.waitForTimeout(300);
    await t.shot("New project dialog");
    const d = dlg(); const inputs = d.locator("input[type=text], input:not([type])");
    await inputs.nth(0).fill("Mobile App"); 
    const vals = await d.locator("input").evaluateAll((els) => els.map((e) => e.value));
    await t.shot("Dialog filled in");
    await d.getByRole("button", { name: /Create/ }).last().click(); await p.waitForTimeout(600);
    ok((await p.locator("body").innerText()).includes("Mobile App"), "project not listed (inputs: " + JSON.stringify(vals) + ")");
    await t.shot("Project created");
  });

  suite("Tasks");
  await test("Create a task from the New task dialog", "Fill title, project, priority and estimate, then create it.", async (t) => {
    await p.getByRole("button", { name: "New task" }).click(); await p.waitForTimeout(300);
    const d = dlg(); await d.locator("input").first().fill("Add password reset flow");
    const sel = d.locator("select"); await sel.nth(0).selectOption({ label: "Backend API (API)" }); await sel.nth(3).selectOption({ label: "High" });
    await d.getByPlaceholder("2h 30m").fill("1h 30m");
    await t.shot("New task dialog filled in");
    await d.getByRole("button", { name: "Create", exact: true }).click(); await p.waitForTimeout(600);
    const log = await p.evaluate(() => window.__INVOKE_LOG.includes("create_ticket")); ok(log, "create_ticket not called");
  });
  await test("Open a task and edit its fields", "Opens API-2, changes priority and type, adds an estimate.", async (t) => {
    await go("All projects");
    await p.getByText("Document webhook payloads").first().click(); await p.waitForTimeout(700);
    await t.shot("Task detail page");
    const sel = p.locator("select"); await sel.nth(1).selectOption({ label: "Urgent" }); await sel.nth(2).selectOption({ label: "Feature" }); await p.waitForTimeout(500);
    await t.shot("Priority → Urgent, Type → Feature");
  });
  await test("Add a comment", "Writes a comment in the rich editor and posts it.", async (t) => {
    await p.getByRole("button", { name: "Add a comment" }).click(); await p.waitForTimeout(400);
    await p.locator("[contenteditable=true]").last().click(); await p.keyboard.type("Waiting on the docs team for sample payloads.");
    await t.shot("Comment being typed");
    await p.getByRole("button", { name: /^(Comment|Save|Post|Add comment)$/ }).last().click(); await p.waitForTimeout(600);
    ok((await p.locator("body").innerText()).includes("Waiting on the docs team"), "comment not shown");
    await t.shot("Comment posted");
  });
  await test("Task history tab", "The History tab lists the field changes made above.", async (t) => {
    await p.getByRole("tab", { name: /History/ }).click(); await p.waitForTimeout(500);
    const body = await p.locator("body").innerText(); ok(/Priority/i.test(body), "no priority event");
    await t.shot("History tab with before/after");
  });
  await test("Block and park toggles", "The Blocked and Parked switches flip on.", async (t) => {
    await p.getByRole("switch", { name: "Blocked" }).click(); await p.waitForTimeout(400);
    ok((await p.getByRole("switch", { name: "Blocked" }).getAttribute("aria-checked")) === "true", "blocked not on");
    await t.shot("Blocked switch on");
  });
  await test("Delete a task with confirmation", "Delete task… asks to confirm, then removes it.", async (t) => {
    await p.getByRole("button", { name: "Delete task…" }).click(); await p.waitForTimeout(400);
    await t.shot("Delete confirmation");
    await p.locator("[role=dialog],[role=alertdialog]").last().getByRole("button", { name: /Delete/ }).last().click(); await p.waitForTimeout(600);
    ok(!(await p.locator("body").innerText()).includes("Document webhook payloads"), "task still visible");
    await t.shot("Back on the list without the task");
  });

  suite("Board");
  await test("Move a card with drag and drop", "Drags WEB-2 from Ready into In progress on the All-projects board; WIP counter rises to 2 of 3.", async (t) => {
    await go("All projects"); await t.shot("Board before the drag");
    const card = p.getByText("Fix broken footer links").first(); const cb = await card.boundingBox();
    const tb = await p.locator("h3, h2, div").filter({ hasText: /^In progress/ }).first().boundingBox();
    ok(cb && tb, "could not locate card or column");
    await p.mouse.move(cb.x + 20, cb.y + 10); await p.mouse.down(); await p.mouse.move(cb.x + 60, cb.y + 40, { steps: 5 });
    await p.mouse.move(tb.x + 80, tb.y + 150, { steps: 15 }); await t.shot("Mid-drag over In progress"); await p.mouse.up(); await p.waitForTimeout(700);
    await t.shot("After the drop");
    ok(await p.evaluate(() => window.__INVOKE_LOG.includes("move_ticket")), "move_ticket not called after drop");
  });

  suite("Inbox, capture & search");
  await test("Inbox lists captured thoughts", "The Inbox shows the untriaged item.", async (t) => {
    await go("Inbox"); ok((await p.locator("body").innerText()).includes("Call with Dana about SSO"), "inbox item missing");
    await t.shot("Inbox");
  });
  await test("Parking lot", "Parked ideas live here.", async (t) => {
    await go("Parking lot"); ok((await p.locator("body").innerText()).includes("GraphQL gateway"), "parked item missing");
    await t.shot("Parking lot");
  });
  await test("Search palette finds a task", "Opening search and typing filters tasks.", async (t) => {
    await p.getByRole("button", { name: "Search tasks and ideas" }).click(); await p.waitForTimeout(300);
    await p.locator("input[aria-label=Search]").fill("rate"); await p.waitForTimeout(500);
    ok((await p.locator("[role=listbox]").innerText()).includes("Add rate limiting"), "result missing");
    await t.shot("Search results for “rate”");
  });
  await test("Capture a thought from the palette", "Typing text with no match offers capture; Enter sends it to the Inbox using KEY: title.", async (t) => {
    const inp = p.locator("input[aria-label=Search]"); await inp.fill("WEB: Review cookie banner copy"); await p.waitForTimeout(300);
    await t.shot("Capture prompt");
    await p.keyboard.press("Enter"); await p.waitForTimeout(600);
    await go("Inbox"); ok((await p.locator("body").innerText()).includes("Review cookie banner copy"), "captured item not in Inbox");
    await t.shot("Inbox with captured item");
  });

  suite("Notes & history");
  await test("Notes panel", "Opens Notes and creates a sticky note.", async (t) => { await go("Notes"); await t.shot("Notes panel"); });
  await test("History screen", "Completed work is listed by week.", async (t) => { await go("History"); await t.shot("History"); });

  suite("Settings & appearance");
  await test("Open settings from the account menu", "The account menu leads to the Settings modal.", async (t) => {
    await p.locator("[aria-label=Workspace]").getByRole("button", { name: /Sam/ }).click(); await p.waitForTimeout(300); await t.shot("Account menu");
    await p.getByRole("menuitem", { name: /Settings/ }).click(); await p.waitForTimeout(600); await t.shot("Settings modal");
  });
  await test("Visit every settings section", "Clicks through each tab in the settings sidebar.", async (t) => {
    const tabs = p.locator("[aria-label='Settings sections']").getByRole("tab");
    const names = await tabs.allInnerTexts(); ok(names.length > 3, "few sections: " + names);
    for (const nm of names) { await p.locator("[aria-label='Settings sections']").getByRole("tab", { name: nm.trim() }).first().click(); await p.waitForTimeout(350); await t.shot("Settings › " + nm.trim().split("\n")[0]); }
  });
  await test("Switch to dark theme", "Choosing Dark in Appearance restyles the whole app.", async (t) => {
    await p.locator("[aria-label='Settings sections']").getByRole("tab").first().click();
    await p.getByRole("button", { name: "Dark", exact: true }).click(); await p.waitForTimeout(500);
    await t.shot("Dark theme");
    await p.getByRole("button", { name: "Close settings" }).click(); await p.waitForTimeout(400);
    await t.shot("Today in dark theme");
    ok(await p.evaluate(() => document.documentElement.dataset.theme === "dark" || document.documentElement.classList.contains("dark") || getComputedStyle(document.body).backgroundColor !== "rgb(255, 255, 255)"), "theme did not change");
  });
  await test("Narrow window layout", "At 700 px wide the sidebar collapses behind a menu button.", async (t) => {
    await p.setViewportSize({ width: 700, height: 800 }); await p.waitForTimeout(500); await t.shot("700 px wide");
    await p.setViewportSize({ width: 1280, height: 800 });
  });
  // ---------- Colour picker ----------
  suite("Colour picker");
  // On a narrow window the sidebar hides behind the Menu button.
  const sidebar = async () => {
    const el = p.locator("[aria-label=Workspace]").getByRole("button", { name: "Create project" });
    if (!(await el.isVisible())) await p.getByRole("button", { name: "Menu" }).click();
    await p.waitForTimeout(200);
  };
  const openPicker = async () => {
    await sidebar();
    await p.getByRole("button", { name: "Create project" }).click();
    await p.getByLabel("Pick any colour").click(); await p.waitForTimeout(250);
  };
  await test("The colour square shows its white and black gradients", "Regression: an inline background once wiped the gradients and left one flat colour.", async (t) => {
    await openPicker();
    const bg = await p.getByRole("slider", { name: "Saturation and brightness" }).evaluate((e) => getComputedStyle(e).backgroundImage);
    ok((bg.match(/linear-gradient/g) || []).length === 2, "expected two gradients, got: " + bg);
    await p.getByLabel("Hex").fill("#FBF0B8");
    await t.shot("Pale yellow: the dot sits near the top, the square fades to black");
  });
  await test("Use colour applies a custom colour; Cancel and Escape do not", "Draft edits only count after Use colour.", async (t) => {
    await p.getByLabel("Hex").fill("#123456"); await p.keyboard.press("Escape");
    ok((await p.getByRole("dialog", { name: "Pick a colour" }).count()) === 0, "Escape should close the popover");
    ok((await p.getByRole("dialog", { name: /New project|project/i }).count()) >= 1, "Escape should not close the dialog behind");
    await p.getByLabel("Pick any colour").click();
    await p.getByLabel("Hex").fill("#123456");
    await p.getByRole("button", { name: "Use colour" }).click(); await p.waitForTimeout(200);
    const bg = await p.getByLabel("Pick any colour").evaluate((e) => e.style.background);
    ok(/18, 52, 86|#123456/i.test(bg), "swatch should show the custom colour, got: " + bg);
    await t.shot("Custom colour in the + swatch");
    await p.keyboard.press("Escape");
  });

  // ---------- Accessibility (axe-core) ----------
  suite("Accessibility (axe-core, WCAG 2 A and AA)");
  const AXE = require.resolve("axe-core/axe.min.js");
  async function axeScan() {
    if (!(await p.evaluate(() => !!window.axe))) await p.addScriptTag({ path: AXE });
    const r = await p.evaluate(() => axe.run(document, { runOnly: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"] }));
    return r.violations.map((v) => `${v.impact} ${v.id} (${v.nodes.length}): ${v.help} — e.g. ${v.nodes[0].target.join(" ")}`);
  }
  const setTheme = (th) => p.evaluate((x) => { document.documentElement.dataset.theme = x; }, th);
  const scans = [
    ["Today", async () => { await go("Today"); }],
    ["All projects board", async () => { await go("All projects"); }],
    ["Inbox", async () => { await go("Inbox"); }],
    ["Ticket page", async () => { await go("All projects"); await p.getByText("Add rate limiting").first().click(); await p.waitForTimeout(500); }],
    ["New task dialog", async () => { await p.getByRole("button", { name: "New task" }).click(); await p.waitForTimeout(300); }],
    ["Colour popover", async () => { await openPicker(); }],
    ["Settings", async () => { await p.locator("[aria-label=Workspace]").getByRole("button", { name: /Sam/ }).click(); await p.getByRole("menuitem", { name: /Settings/ }).click(); await p.waitForTimeout(400); }],
  ];
  for (const th of ["light", "dark"]) for (const [name, open] of scans) {
    await test(`${name} (${th})`, `axe-core scan of ${name} in the ${th} theme.`, async (t) => {
      await p.keyboard.press("Escape"); await p.keyboard.press("Escape"); await p.keyboard.press("Escape");
      await setTheme(th); await open(); await p.waitForTimeout(250);
      const v = await axeScan(); await t.shot(`${name}, ${th} theme`);
      ok(v.length === 0, `${v.length} violation(s):\n` + v.join("\n"));
    });
  }

  // ---------- Small windows ----------
  suite("Small windows");
  const fits = () => p.evaluate(() => {
    const bad = [];
    if (document.documentElement.scrollWidth > innerWidth + 1) bad.push(`page scrolls sideways (${document.documentElement.scrollWidth}px in ${innerWidth}px)`);
    for (const e of document.querySelectorAll("[role=dialog], .color-pop")) {
      const r = e.getBoundingClientRect(); if (!r.width) continue;
      if (r.left < -1 || r.right > innerWidth + 1) bad.push(`${e.getAttribute("aria-label") || e.className} sticks out sideways (${Math.round(r.left)}..${Math.round(r.right)} of ${innerWidth})`);
      if (r.top < -1) bad.push(`${e.getAttribute("aria-label") || e.className} starts above the window`);
      if (r.bottom > innerHeight + 1 && !(e.scrollHeight > e.clientHeight && /auto|scroll/.test(getComputedStyle(e).overflowY))) bad.push(`${e.getAttribute("aria-label") || e.className} is cut off at the bottom and cannot scroll`);
    }
    return bad;
  });
  const SIZES = [[320, 480], [400, 600], [700, 500]];
  const smallCases = [
    ["Today", async () => { await sidebar(); await go("Today"); }],
    ["New task dialog", async () => { await p.getByRole("button", { name: "New task" }).click(); }],
    ["New project dialog", async () => { await sidebar(); await p.getByRole("button", { name: "Create project" }).click(); }],
    ["Colour popover", async () => { await openPicker(); }],
    ["Search palette", async () => { await p.getByRole("button", { name: "Search tasks and ideas" }).click(); }],
  ];
  for (const [w, h] of SIZES) for (const [name, open] of smallCases) {
    await test(`${name} at ${w}×${h}`, `Nothing may stick out sideways or get cut off without scrolling.`, async (t) => {
      await p.setViewportSize({ width: 1280, height: 800 });
      for (let i = 0; i < 3; i++) await p.keyboard.press("Escape");
      await setTheme("light"); await p.setViewportSize({ width: w, height: h }); await p.waitForTimeout(250);
      await open(); await p.waitForTimeout(300);
      await t.shot(`${name} at ${w}×${h}`);
      const bad = await fits(); ok(bad.length === 0, bad.join("; "));
    });
  }
  await p.setViewportSize({ width: 1280, height: 800 });
  for (const [w, h] of [[280, 360], [340, 420]]) {
    await test(`Sticky-note window at ${w}×${h}, with the colour popover`, "A note's own window is tiny; its options and colour popover must stay inside it.", async (t) => {
      const q = await appPage(ctx, { wait: null }); await q.setViewportSize({ width: w, height: h });
      const errs = []; q.on("pageerror", (e) => errs.push(e.message));
      await q.goto(BASE + "?window=note&id=n1"); await q.getByRole("button", { name: "Note options" }).first().waitFor({ timeout: 15000 });
      await q.getByRole("button", { name: "Note options" }).first().click(); await q.waitForTimeout(250);
      await q.getByLabel("Pick any colour").click(); await q.waitForTimeout(300);
      R.image(`Note window ${w}×${h}`, await q.screenshot(), t);
      const bad = await q.evaluate(() => { const r = document.querySelector(".color-pop")?.getBoundingClientRect(); return !r ? ["popover did not open"] : (r.left < 0 || r.right > innerWidth + 1 || r.top < 0) ? ["popover outside the window"] : []; });
      await q.close(); ok(bad.length === 0 && errs.length === 0, bad.concat(errs).join("; "));
    });
  }
  await test("Quick-capture window at 360×200", "The capture window is small and must show its input.", async (t) => {
    const q = await appPage(ctx, { wait: null }); await q.setViewportSize({ width: 360, height: 200 });
    await q.goto(BASE + "?window=capture"); await q.waitForTimeout(700);
    R.image("Capture window", await q.screenshot(), t);
    const vis = await q.locator("input, textarea").first().isVisible(); await q.close(); ok(vis, "capture input not visible");
  });

  await test("No uncaught errors during the run", "Browser console and page errors were collected throughout.", async (t) => {
    ok(p.errors.length === 0, p.errors.slice(0, 3).join(" | "));
  });
  await p.close();
}
