// Visual regression: screenshots of the main screens compared with saved
// reference images (tests/visual/<platform>-<browser>/). The clock is frozen,
// so dates on screen don't change from day to day.
//
// - A screen that differs by more than the tolerance fails; the report shows
//   the reference, the new screenshot and the changed pixels in red.
// - A screen with no reference yet saves one and passes with a note.
// - --update replaces the references with the new screenshots. Do that only
//   after checking in the report that the change is intended.
import fs from "node:fs";
import path from "node:path";
import { appPage, ok, TESTS } from "./lib/harness.mjs";

const FROZEN = new Date("2026-06-15T10:00:00");
// Share of pixels allowed to differ (font smoothing, sub-pixel layout).
const TOLERANCE = Number(process.env.E2E_VISUAL_TOLERANCE ?? 0.002);
const DIR = path.join(TESTS, "visual", `${process.platform}-${process.env.E2E_CHANNEL ?? "msedge"}`);

const go = (p, route) => p.evaluate((r) => window.__nav.getState().go(r), route);
const theme = (p, t) => p.evaluate((x) => (document.documentElement.dataset.theme = x), t);
const openSettings = async (p) => {
  await p.locator("[aria-label=Workspace]").getByRole("button", { name: /Sam/ }).click();
  await p.getByRole("menuitem", { name: /Settings/ }).click();
};

// [file name, description, options, steps]
const SCREENS = [
  ["today", "Today, light theme", {}, async () => {}],
  ["today-dark", "Today, dark theme", {}, (p) => theme(p, "dark")],
  ["board", "All-projects board", {}, (p) => go(p, { name: "board" })],
  ["list", "All tasks list", {}, (p) => go(p, { name: "list" })],
  ["inbox", "Inbox", {}, (p) => go(p, { name: "inbox" })],
  ["history", "History", {}, (p) => go(p, { name: "history" })],
  ["notes", "Notes", {}, (p) => go(p, { name: "notes" })],
  ["project-overview", "Project overview", {}, (p) => go(p, { name: "project", id: "p1", view: "overview" })],
  ["ticket", "Task page", {}, (p) => go(p, { name: "ticket", id: "t101" })],
  ["new-task", "New task dialog", {}, (p) => p.getByRole("button", { name: "New task" }).click()],
  ["settings", "Settings", {}, openSettings],
  [
    "colour-popover",
    "Colour popover over the new project dialog",
    {},
    async (p) => {
      await p.getByRole("button", { name: "Create project" }).click();
      await p.getByLabel("Pick any colour").click();
    },
  ],
  ["narrow-today", "Today at 400×600", { size: [400, 600] }, async () => {}],
  ["calendar", "Calendar, month", {}, async (p) => { await go(p, { name: "calendar" }); await p.getByRole("button", { name: "Month", exact: true }).click(); }],
  ["calendar-dark", "Calendar, month, dark theme", {}, async (p) => { await theme(p, "dark"); await (async (p) => { await go(p, { name: "calendar" }); await p.getByRole("button", { name: "Month", exact: true }).click(); })(p); }],
  ["calendar-week", "Calendar, week", {}, async (p) => { await go(p, { name: "calendar" }); await p.getByRole("button", { name: "Week", exact: true }).click(); }],
  ["calendar-long-list", "Calendar with 30 tasks without a date, scrolled", {}, async (p) => { await p.evaluate(async () => { for (let i = 1; i <= 30; i++) await window.__TAURI_INTERNALS__.invoke("create_ticket", { input: { project_id: "p1", title: "Undated task " + i, status: "backlog" } }); }); await go(p, { name: "calendar" }); await p.getByRole("button", { name: "Month", exact: true }).click(); await p.locator(".cal-panel-scroll").evaluate((el) => { el.scrollTop = 400; }); }],
  ["calendar-medium", "Calendar at 960×800, No due date panel closed", { size: [960, 800] }, async (p) => { await go(p, { name: "calendar" }); await p.getByRole("button", { name: "Month", exact: true }).click(); }],
  ["narrow-calendar", "Calendar at 400×800", { size: [400, 800] }, async (p) => { await go(p, { name: "calendar" }); await p.getByRole("button", { name: "Month", exact: true }).click(); }],
  ["reports", "Reports", { size: [1280, 1400] }, (p) => go(p, { name: "reports" })],
  ["reports-dark", "Reports, dark theme", { size: [1280, 1400] }, async (p) => { await theme(p, "dark"); await go(p, { name: "reports" }); }],
  ["narrow-reports", "Reports at 400×1800", { size: [400, 1800] }, (p) => go(p, { name: "reports" })],
  ["note-window", "Sticky-note window", { size: [340, 420], search: "?window=note&id=n1", wait: null }, async () => {}],
  ["capture-window", "Quick-capture window", { size: [360, 200], search: "?window=capture", wait: null }, async () => {}],
  ["welcome", "Welcome screen (first start)", { mock: { welcome: true }, wait: null }, async () => {}],
];

/** Compares two PNGs in the browser; returns the share of changed pixels and a diff image. */
async function compare(page, a, b) {
  return page.evaluate(
    async ([a, b]) => {
      const load = (src) =>
        new Promise((res, rej) => {
          const i = new Image();
          i.onload = () => res(i);
          i.onerror = rej;
          i.src = src;
        });
      const [ia, ib] = await Promise.all([load(a), load(b)]);
      if (ia.width !== ib.width || ia.height !== ib.height)
        return { sizeChanged: `${ia.width}×${ia.height} → ${ib.width}×${ib.height}`, share: 1 };
      const c = document.createElement("canvas");
      c.width = ia.width;
      c.height = ia.height;
      const x = c.getContext("2d", { willReadFrequently: true });
      x.drawImage(ia, 0, 0);
      const da = x.getImageData(0, 0, c.width, c.height).data;
      x.clearRect(0, 0, c.width, c.height);
      x.drawImage(ib, 0, 0);
      const db = x.getImageData(0, 0, c.width, c.height).data;
      const out = x.createImageData(c.width, c.height);
      let bad = 0;
      for (let i = 0; i < da.length; i += 4) {
        const d = Math.max(Math.abs(da[i] - db[i]), Math.abs(da[i + 1] - db[i + 1]), Math.abs(da[i + 2] - db[i + 2]));
        if (d > 40) {
          bad++;
          out.data.set([230, 30, 50, 255], i);
        } else {
          const g = 255 - (255 - (db[i] + db[i + 1] + db[i + 2]) / 3) * 0.25;
          out.data.set([g, g, g, 255], i);
        }
      }
      x.putImageData(out, 0, 0);
      return { share: bad / (c.width * c.height), bad, diff: c.toDataURL("image/png") };
    },
    [a, b].map((buf) => "data:image/png;base64," + buf.toString("base64")),
  );
}

export default async function visual(R, ctx, { update }) {
  R.suite(
    "Visual regression (screenshots against references)",
    `References: ${path.relative(process.cwd(), DIR)}. Tolerance ${(TOLERANCE * 100).toFixed(2)}% of pixels. Clock frozen at ${FROZEN.toISOString()}.`,
  );
  fs.mkdirSync(DIR, { recursive: true });
  await ctx.clock.setFixedTime(FROZEN);
  const blank = await ctx.newPage();
  for (const [file, desc, o, steps] of SCREENS) {
    await R.test(`${desc}`, `Screenshot "${file}" matches its reference.`, async (t) => {
      const p = await appPage(ctx, { search: o.search ?? "", mock: o.mock ?? {}, wait: o.wait === undefined ? "text=Today's focus" : o.wait });
      try {
        if (o.size) await p.setViewportSize({ width: o.size[0], height: o.size[1] });
        await p.waitForTimeout(400);
        await steps(p);
        await p.waitForTimeout(500);
        await p.evaluate(() => document.fonts.ready);
        const shot = await p.screenshot({ animations: "disabled", caret: "hide" });
        ok(p.errors.length === 0, p.errors.join("; "));
        const ref = path.join(DIR, `${file}.png`);
        if (update || !fs.existsSync(ref)) {
          fs.writeFileSync(ref, shot);
          R.image("New reference", shot, t);
          t.note(update ? "Reference updated (--update)." : "No reference yet: this screenshot is now the reference.");
          return;
        }
        const old = fs.readFileSync(ref);
        const r = await compare(blank, old, shot);
        t.note(r.sizeChanged ? `Size changed: ${r.sizeChanged}` : `${r.bad} pixels differ (${(r.share * 100).toFixed(3)}%)`);
        if (r.share > TOLERANCE) {
          R.image("Reference", old, t);
          R.image("Now", shot, t);
          if (r.diff) R.image("Changed pixels (red)", Buffer.from(r.diff.split(",")[1], "base64"), t);
          throw new Error(
            `${file} looks different from its reference: ${(r.share * 100).toFixed(2)}% of pixels changed. If the change is intended, run: node tests/run.mjs visual --update`,
          );
        }
        R.image("Now (matches the reference)", shot, t);
      } finally {
        await p.close();
      }
    });
  }
  await blank.close();
}
