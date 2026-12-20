// Faults: what the interface does when the backend breaks.
//
// 1. Every action fails. Each button in tests/buttons.json that changes
//    data is clicked with its backend call failing. The app must stay up
//    (no crash, no blank window), tell the person what went wrong, keep an
//    open form open (so nothing typed is lost), and do the action when it
//    is clicked again once the backend works.
// 2. Every screen fails to load. Each screen is opened with every read
//    failing. It must stay up, say it couldn't load, and show its content
//    once the backend works again.
// 3. The app starts with the backend broken: it must not show a blank window.
// 4. A slow backend and a double click: "create" buttons must not create
//    the thing twice.
import fs from "node:fs";
import { appPage, ok } from "./lib/harness.mjs";
import { crawler, MANIFEST, routeKey } from "./buttons.mjs";

const WAIT = 700;
const MESSAGE = /Simulated failure/;
// Calls a screen makes to show its data.
const READS = [
  "get_settings", "app_info", "get_today", "list_projects", "list_tickets", "search_tickets", "get_ticket", "counts",
  "list_labels", "project_labels", "list_epics", "list_epics_with_stats", "list_releases", "project_overview",
  "list_history", "list_notes", "get_note", "list_board_columns", "get_profile_picture", "ticket_history",
  "recent_activity", "agent_setups", "list_backups", "backup_key", "storage_info", "sync_status",
];

/** Runs in the page: is the app still there, and was the failure shown? */
function state() {
  const root = document.querySelector("#root");
  const text = document.body.innerText;
  const alert = [...document.querySelectorAll("[role=alert]")].some((e) => e.getBoundingClientRect().height > 0 && e.textContent.trim());
  return {
    alive: !!root && root.innerText.trim().length > 0,
    shell: !!document.querySelector("[aria-label=Workspace]"),
    told: /Simulated failure/.test(text) || alert,
    layers: [...document.querySelectorAll("[role=dialog], [role=alertdialog]")].filter((e) => e.getBoundingClientRect().height > 0).length,
    // Fields the person may have typed in, inside an open dialog.
    fields: document.querySelectorAll(
      ":is([role=dialog], [role=alertdialog]) :is(input:not([type=checkbox], [type=radio], [type=hidden]), textarea, [contenteditable=true])",
    ).length,
    text: text.slice(0, 4000),
  };
}
const calls = (p) => p.evaluate(() => window.__CALLS.slice());
const setFaults = (p, faults) => p.evaluate((f) => (window.__FAULTS = f), faults);

export default async function faults(R, ctx) {
  const manifest = JSON.parse(fs.readFileSync(MANIFEST, "utf8"));
  const c = crawler(ctx);
  const at = (v) => ({ ...v.at, layers: [] });
  const openAt = async (v) => {
    const pl = at(v);
    const p = await c.open(pl);
    if (p) p.place = pl;
    return p;
  };

  // ---- 1. Actions -------------------------------------------------------
  R.suite(
    "Faults: every action with its backend call failing",
    "Each button that changes data, clicked while its backend call fails. Checked: the app stays up, says what went wrong, keeps an open form open, and the action works when clicked again.",
  );
  const actions = Object.entries(manifest)
    .map(([key, v]) => [key, v, v.effects.filter((e) => e.startsWith("call:") && !e.startsWith("call:plugin:")).map((e) => e.slice(5))])
    .filter(([, v, cmds]) => v.at && cmds.length);
  const byPlace = new Map();
  for (const a of actions) byPlace.set(a[1].where, [...(byPlace.get(a[1].where) ?? []), a]);

  for (const [where, list] of byPlace) {
    await R.test(`${where}`, `${list.length} action(s).`, async (t) => {
      const lines = [];
      let shot = false;
      for (const [key, v, cmds] of list) {
        const p = await openAt(v);
        const b = p && (await c.find(p, key));
        if (!b) {
          lines.push(`✗ ${key}: could not be reached`);
          continue;
        }
        const before = await p.evaluate(state);
        await setFaults(p, Object.fromEntries(cmds.map((x) => [x, { fail: true }])));
        const errs = p.errors.length;
        await c.click(p, b);
        await p.waitForTimeout(WAIT);
        const after = await p.evaluate(state);
        const failed = (await calls(p)).filter((x) => !x.ok).map((x) => x.cmd);
        const problems = [];
        if (!failed.length) problems.push(`never called ${cmds.join(", ")}`);
        if (!after.alive || (v.at.win === "main" && !v.at.mock?.welcome && !after.shell)) problems.push("the app went blank");
        if (p.errors.length > errs) problems.push("error in the page: " + p.errors.slice(errs)[0]);
        if (failed.length && !after.told) problems.push("the person is not told it failed");
        // A confirmation may close (the error toast says what happened); a form must not.
        if (v.at.steps.length && before.fields > 0 && after.layers < before.layers && failed.length)
          problems.push("the dialog closed although the change failed (what was typed is lost)");
        if (problems.length && !shot) {
          shot = true;
          await t.shot(`After ${key} failed`, p);
        }
        // Try again with the backend working, from where the person is now.
        let retry = "";
        if (!problems.length) {
          await setFaults(p, {});
          const again = await c.find(p, key);
          if (again) {
            const n = (await calls(p)).length;
            await c.click(p, again);
            await p.waitForTimeout(WAIT);
            const worked = (await calls(p)).slice(n).some((x) => x.ok && cmds.includes(x.cmd));
            const errs2 = p.errors.length > errs;
            if (!worked) problems.push("clicking again with the backend working did not do it");
            else if (errs2) problems.push("error in the page on the retry");
            else retry = "; retry worked";
          } else retry = "; button gone after the failure (navigated or closed), no retry";
        }
        lines.push(`${problems.length ? "✗" : "✓"} ${key} [${cmds.join(", ")}]${problems.length ? "  ← " + problems.join("; ") : retry}`);
      }
      t.note(lines.join("\n"));
      const bad = lines.filter((l) => l.startsWith("✗"));
      ok(bad.length === 0, `${bad.length} of ${list.length} failed:\n${bad.join("\n")}`);
    });
  }

  // ---- 2. Screens -------------------------------------------------------
  R.suite(
    "Faults: every screen with its data failing to load",
    "Each screen opened while every read from the backend fails, then again once it works.",
  );
  const routes = [...new Set(Object.values(manifest).map((v) => v.at?.win === "main" && !v.at.mock?.welcome && v.at.route).filter(Boolean))];
  for (const route of routes) {
    const name = routeKey(route);
    let p;
    await R.test(
      `Screen: ${name}`,
      "Opened with every read failing: stays up and says so; then shows its content when the backend works.",
      async (t) => {
        p = await appPage(ctx);
        await setFaults(p, Object.fromEntries(READS.map((x) => [x, { fail: true }])));
        // Drop cached data so the screen has to load it again.
        await p.evaluate((r) => window.__nav.getState().go(JSON.parse(r)), route);
        await p.evaluate(() => window.__queryClient.resetQueries());
        await p.waitForTimeout(1500);
        const down = await p.evaluate(state);
        await t.shot("Backend failing", p);
        const problems = [];
        if (!down.alive || !down.shell) problems.push("the app went blank");
        if (p.errors.length) problems.push("error in the page: " + p.errors[0]);
        if (!down.told) problems.push("the person is not told the screen couldn't load");
        await setFaults(p, {});
        // Away and back, so the screen loads again.
        await p.evaluate((n) => window.__nav.getState().go({ name: n }), name === "history" ? "today" : "history");
        await p.waitForTimeout(300);
        await p.evaluate((r) => window.__nav.getState().go(JSON.parse(r)), route);
        await p.waitForTimeout(1500);
        const up = await p.evaluate(state);
        await t.shot("Backend working again", p);
        if (MESSAGE.test(up.text)) problems.push("still shows the failure after the backend works again");
        ok(problems.length === 0, problems.join("; "));
      },
      undefined,
    );
    await p?.close();
  }

  // ---- 3. Start-up ------------------------------------------------------
  R.suite("Faults: the app starts with the backend broken", "Settings, or everything, failing from the first call.");
  for (const [label, failing, opts] of [
    ["Settings can't be read", ["get_settings"], {}],
    ["Nothing can be read", READS, {}],
    ["Sticky-note window, note can't be read", ["get_note", "list_notes"], { search: "?window=note&id=n1" }],
    ["Quick-capture window, projects can't be read", ["list_projects", "get_settings"], { search: "?window=capture" }],
  ]) {
    let p;
    await R.test(label, "The window must show something useful, not a blank page.", async (t) => {
      p = await appPage(ctx, { ...opts, wait: null, mock: { faults: Object.fromEntries(failing.map((x) => [x, { fail: true }])) } });
      await p.waitForTimeout(2500);
      const s = await p.evaluate(state);
      await t.shot(label, p);
      const problems = [];
      if (!s.alive) problems.push("blank window");
      if (p.errors.length) problems.push("error in the page: " + p.errors[0]);
      if (!s.told) problems.push("the person is not told what is wrong");
      ok(problems.length === 0, problems.join("; "));
    });
    await p?.close();
  }

  // ---- 4. Double clicks -------------------------------------------------
  R.suite("Faults: a slow backend and a double click", "Buttons that create something, clicked twice quickly while the backend takes 1.5 s to answer.");
  const creates = actions.filter(([, , cmds]) => cmds.some((x) => /^(create_|capture_|add_comment)/.test(x)));
  await R.test("Nothing is created twice", `${creates.length} create button(s).`, async (t) => {
    const lines = [];
    for (const [key, v, cmds] of creates) {
      const make = cmds.filter((x) => /^(create_|capture_|add_comment)/.test(x));
      const p = await openAt(v);
      const b = p && (await c.find(p, key));
      if (!b) {
        lines.push(`✗ ${key}: could not be reached`);
        continue;
      }
      await setFaults(p, Object.fromEntries(make.map((x) => [x, { delay: 1500 }])));
      const loc = p.locator(`[data-bt="${b.i}"]`);
      await loc.click();
      await loc.click({ timeout: 300, force: true }).catch(() => {});
      await p.waitForTimeout(2200);
      const n = (await calls(p)).filter((x) => make.includes(x.cmd)).length;
      lines.push(`${n > 1 ? "✗" : "✓"} ${key}: ${make.join(", ")} called ${n} time(s)`);
    }
    t.note(lines.join("\n"));
    const bad = lines.filter((l) => l.startsWith("✗"));
    ok(bad.length === 0, bad.join("\n"));
  });

  for (const p of c.pages.values()) await p.close();
}
