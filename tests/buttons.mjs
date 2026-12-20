// Button coverage: finds every button in the interface, clicks each one on a
// fresh page and checks that it does what tests/buttons.json says it does.
//
// How it finds them: it starts on Today, the sticky-note window, the
// quick-capture window and the welcome screen, lists every visible button
// (buttons, menu items, tabs, switches and links), and clicks each. A click
// that opens a screen, dialog or menu adds that place to the list, so the
// crawl reaches every screen and dialog a person can reach by clicking.
//
// What it checks for each button:
//   - it is in tests/buttons.json: a new button with no entry fails, so new
//     buttons can't ship untested;
//   - clicking it has the same effects as listed there (opens a dialog,
//     goes to a screen, calls the backend, toggles, changes the page);
//   - clicking it causes no error, and it does something visible;
//   - every listed button still exists (a missing one fails too).
//
// After checking a new or changed button by hand, accept the current list:
//   node tests/run.mjs buttons --update
//
// Names are normalised so data doesn't count as interface: task titles and
// project names become {data}, keys like WEB-2 become {key}, numbers #.
import fs from "node:fs";
import path from "node:path";
import { BASE, MOCK, ok, ROOT, TESTS } from "./lib/harness.mjs";

export const MANIFEST = path.join(TESTS, "buttons.json");
const MAX_DEPTH = 3;
const WAIT = 350;

// Backend calls that only read: they happen on every screen and say nothing
// about what a button did.
export const READ = /^(list_|get_|search_|counts$|project_overview$|ticket_history$|ticket_revision$|recent_activity$|storage_info$|sync_status$|app_info$|agent_setups$|backup_key$|project_labels$|workspace_is_locked$|export_preview$|preview_restore$|set_unsaved$|plugin:event\||plugin:.*\|is_)/;

/** Runs in the page: lists the buttons a person can click right now. */
function listButtons(data) {
  const SEL = "button, [role=button], [role=menuitem], [role=menuitemradio], [role=menuitemcheckbox], [role=tab], [role=switch], a[href]";
  const LAYER = "[role=dialog], [role=alertdialog], [role=menu]";
  const visible = (el) => {
    if (el.closest("[aria-hidden=true], [inert]")) return false;
    const r = el.getBoundingClientRect();
    if (r.width < 1 || r.height < 1) return false;
    const cs = getComputedStyle(el);
    return cs.visibility !== "hidden" && cs.display !== "none";
  };
  const clean = (s) => (s || "").replace(/\s+/g, " ").trim();
  const sorted = [...data].sort((a, b) => b.length - a.length);
  const norm = (s) => {
    for (const d of sorted) s = s.split(d).join("{data}");
    return s.replace(/\b[A-Z][A-Z0-9]{1,4}-\d+\b/g, "{key}").replace(/\d+/g, "#").slice(0, 80);
  };
  const byIds = (ids) => clean(ids.split(/\s+/).map((id) => document.getElementById(id)?.textContent ?? "").join(" "));
  const nameOf = (el) => {
    let n = el.getAttribute("aria-label");
    if (!n && el.getAttribute("aria-labelledby")) n = byIds(el.getAttribute("aria-labelledby"));
    if (!n) n = el.innerText || el.textContent;
    if (!clean(n)) n = el.getAttribute("title");
    return clean(n).slice(0, 100);
  };
  const layerName = (l) =>
    norm(clean(l.getAttribute("aria-label") || (l.getAttribute("aria-labelledby") && byIds(l.getAttribute("aria-labelledby"))) || l.querySelector("h1, h2, h3")?.textContent || l.getAttribute("role")));
  const layers = [...document.querySelectorAll(LAYER)].filter(visible);
  const top = layers.at(-1) ?? null;
  const region = (el) => {
    const l = el.closest(LAYER);
    if (l) return "layer:" + layerName(l);
    if (el.closest(".titlebar")) return "titlebar";
    if (el.closest("[aria-label=Workspace]")) return "sidebar";
    if (el.closest(".topbar")) return "topbar";
    return el.closest("main") ? "screen" : "app";
  };
  document.querySelectorAll("[data-bt]").forEach((e) => e.removeAttribute("data-bt"));
  const out = [];
  for (const el of document.querySelectorAll(SEL)) {
    if (top && !top.contains(el)) continue;
    if (!visible(el) || el.disabled || el.getAttribute("aria-disabled") === "true") continue;
    const name = nameOf(el);
    const role = el.getAttribute("role") || (el.tagName === "A" ? "link" : "button");
    el.dataset.bt = String(out.length);
    out.push({ i: out.length, role, name, norm: norm(name || "(no name)"), region: region(el) });
  }
  return { buttons: out, layers: layers.map(layerName) };
}

/** Runs in the page: what the next click is compared against. */
function snapshot(i) {
  const el = i == null ? null : document.querySelector(`[data-bt="${i}"]`);
  const r = window.__nav?.getState().route;
  const text = document.body.innerText;
  let h = 0;
  for (let k = 0; k < text.length; k++) h = (h * 31 + text.charCodeAt(k)) | 0;
  const a = document.activeElement;
  const scrolled = [document.scrollingElement, ...document.querySelectorAll("main, .scroll")].reduce((n, e) => n + (e?.scrollTop ?? 0), 0);
  return {
    focus: a && a !== document.body ? a.tagName + "#" + a.id + "@" + (a.dataset?.bt ?? "") : "",
    focusBt: a?.dataset?.bt ?? "",
    scroll: Math.round(scrolled),
    current: !!el && ["aria-current", "aria-selected", "aria-pressed", "aria-checked"].some((x) => { const v = el.getAttribute(x); return v && v !== "false"; }),
    hash: location.hash,
    route: r ? JSON.stringify(r) : "",
    calls: window.__INVOKE_LOG?.length ?? 0,
    attrs: el ? ["aria-pressed", "aria-checked", "aria-expanded", "aria-selected"].map((a) => el.getAttribute(a)).join("|") : "",
    text: h + ":" + text.length + ":" + document.querySelectorAll("*").length,
    theme: document.documentElement.dataset.theme ?? "",
  };
}

export const routeKey = (json) => {
  if (!json) return "";
  const r = JSON.parse(json);
  return [r.name, r.view, r.epicId && "epic", r.releaseId && "release", r.due].filter(Boolean).join("/");
};

/**
 * Opens places and finds and clicks buttons in them. A place is a window
 * (search, backend options), a route, and the button keys that open its
 * dialogs and menus; every open starts from a fresh page and backend.
 */
export function crawler(ctx) {
  // One page per place kind (window + backend options); reloaded per click.
  const pages = new Map();
  async function pageFor(pl) {
    const k = pl.search + JSON.stringify(pl.mock);
    const old = pages.get(k);
    // A page reloaded hundreds of times can crash the browser tab: start a new one now and then.
    if (old && ++old.loads < 40 && !old.isClosed()) return old;
    if (old) await old.close().catch(() => {});
    const p = await ctx.newPage();
    p.setDefaultTimeout(2500);
    p.setDefaultNavigationTimeout(30000);
    p.errors = [];
    p.loads = 0;
    p.on("pageerror", (e) => p.errors.push(e.message));
    p.on("dialog", (d) => {
      p.nativeDialog = true;
      d.dismiss().catch(() => {});
    });
    p.on("download", () => (p.downloaded = true));
    // Fresh every load: the sidebar keeps which projects are open in storage.
    await p.addInitScript(() => {
      localStorage.clear();
      sessionStorage.clear();
    });
    await p.addInitScript((o) => (window.__MOCK_OPTS = o), pl.mock);
    p.on("filechooser", () => (p.fileChooser = true));
    await p.addInitScript({ path: MOCK });
    pages.set(k, p);
    return p;
  }
  let popups = 0;
  const popupCount = () => popups;
  ctx.on("page", async (pg) => {
    if (await pg.opener()) {
      popups++;
      pg.close().catch(() => {});
    }
  });

  /** Loads the place from scratch: fresh backend, route, then the clicks that open its layers. */
  async function open(pl) {
    const p = await pageFor(pl);
    p.place = pl;
    await p.goto(BASE + pl.search);
    await p.waitForFunction(() => document.querySelector("#root")?.children.length, null, { timeout: 20000 });
    await p.waitForTimeout(300);
    if (pl.route && pl.route !== '{"name":"today"}') {
      await p.evaluate((r) => window.__nav?.getState().go(JSON.parse(r)), pl.route);
      await p.waitForTimeout(WAIT);
    }
    for (const key of pl.steps) {
      const b = await find(p, key);
      if (!b) return null;
      await click(p, b);
      await p.waitForTimeout(WAIT);
    }
    p.errors.length = 0;
    return p;
  }
  const data = (p) => p.evaluate(() => window.__MOCK_DATA?.() ?? []);
  const keyOf = (pl, b) => {
    const region = b.region === "screen" ? `${pl.win === "main" ? "screen:" + routeKey(pl.route) : pl.win}` : b.region;
    return `${region} | ${b.role} | ${b.norm}`;
  };
  async function list(p) {
    return p.evaluate(listButtons, await data(p));
  }
  async function find(p, key) {
    const { buttons } = await list(p);
    return buttons.find((b) => p.place && keyOf(p.place, b) === key) ?? null;
  }
  async function click(p, b) {
    const loc = p.locator(`[data-bt="${b.i}"]`);
    // Controls whose middle is off screen (the skip link) are reached with the keyboard.
    const off = await loc.evaluate((e) => {
      const r = e.getBoundingClientRect();
      const x = r.left + r.width / 2, y = r.top + r.height / 2;
      return x < 0 || y < 0 || x > innerWidth || y > innerHeight;
    });
    if (off) return loc.evaluate((e) => {
      e.focus();
      e.click();
    });
    try {
      await loc.click({ timeout: 1500 });
    } catch {
      await loc.click({ force: true, timeout: 1500 });
    }
  }

  return { open, list, find, click, keyOf, pages, popupCount };
}

export default async function buttons(R, ctx, { update }) {
  const manifest = fs.existsSync(MANIFEST) ? JSON.parse(fs.readFileSync(MANIFEST, "utf8")) : {};
  R.suite(
    "Buttons (every button clicked and checked)",
    "Each place below is a screen, dialog or menu the crawl reached. Every button in it was clicked on a freshly loaded page and its effects compared with tests/buttons.json.",
  );

  const roots = [
    { win: "main", search: "", mock: {}, route: '{"name":"today"}', steps: [] },
    { win: "note window", search: "?window=note&id=n1", mock: {}, route: "", steps: [] },
    { win: "capture window", search: "?window=capture", mock: {}, route: "", steps: [] },
    { win: "welcome", search: "", mock: { welcome: true }, route: "", steps: [] },
  ];
  const placeId = (pl) => [pl.win, routeKey(pl.route), ...pl.layers].filter(Boolean).join(" › ");
  const queue = roots.map((r) => ({ ...r, layers: [] }));
  const seenPlaces = new Set();
  const seenRoutes = new Set(['{"name":"today"}']);
  const found = new Map(); // key -> { where, effects, name }
  const problems = new Map(); // key -> text

  const c = crawler(ctx);
  const { open, list, find, click, keyOf, pages } = c;

  while (queue.length) {
    const pl = queue.shift();
    const id = placeId(pl);
    if (seenPlaces.has(id) || pl.steps.length > MAX_DEPTH) continue;
    seenPlaces.add(id);
    let p = await open(pl);
    if (!p) continue;
    const { buttons: here } = await list(p);
    const keys = [...new Set(here.map((b) => keyOf(pl, b)))].filter((k) => !found.has(k));
    if (!keys.length) continue;

    await R.test(
      id,
      `${keys.length} button(s) first found here.`,
      async (t) => {
        await t.shot("Before clicking", p);
        const lines = [];
        let first = true;
        for (const key of keys) {
          if (!first) p = await open(pl);
          first = false;
          const b = p && (await find(p, key));
          if (!b) {
            problems.set(key, "could not be found again after reloading");
            lines.push(`✗ ${key}: could not be found again after reloading`);
            continue;
          }
          const before = await p.evaluate(snapshot, b.i);
          const { layers: layersBefore } = await list(p);
          p.nativeDialog = p.downloaded = p.fileChooser = false;
          const popupsBefore = c.popupCount();
          const errsBefore = p.errors.length;
          try {
            await click(p, await find(p, key));
          } catch (e) {
            problems.set(key, "could not be clicked: " + String(e.message).split("\n")[0]);
            lines.push(`✗ ${key}: could not be clicked`);
            continue;
          }
          await p.waitForTimeout(WAIT);
          const after = await p.evaluate(snapshot, null);
          const attrsAfter = (await find(p, key)) ? await p.evaluate(snapshot, (await find(p, key)).i) : null;
          const { layers: layersAfter } = await list(p);
          const effects = new Set();
          if (after.route !== before.route) {
            effects.add("go:" + routeKey(after.route));
            if (!seenRoutes.has(after.route)) {
              seenRoutes.add(after.route);
              queue.push({ ...pl, route: after.route, steps: [], layers: [] });
            }
          }
          for (const l of layersAfter.filter((l) => !layersBefore.includes(l))) {
            effects.add("open:" + l);
            queue.push({ ...pl, steps: [...pl.steps, key], layers: [...pl.layers, l] });
          }
          for (const l of layersBefore.filter((l) => !layersAfter.includes(l))) effects.add("close:" + l);
          const calls = await p.evaluate((n) => window.__INVOKE_LOG.slice(n), before.calls);
          for (const c of calls) if (!READ.test(c)) effects.add("call:" + c);
          if (attrsAfter && attrsAfter.attrs !== before.attrs) effects.add("toggle");
          if (after.theme !== before.theme) effects.add("theme");
          if (after.hash !== before.hash) effects.add("anchor:" + after.hash);
          if (p.nativeDialog) effects.add("native-dialog");
          if (p.downloaded) effects.add("download");
          if (c.popupCount() > popupsBefore) effects.add("window");
          if (p.fileChooser) effects.add("file-chooser");
          if (!effects.size && after.text !== before.text) effects.add("change");
          if (!effects.size && after.scroll !== before.scroll) effects.add("scroll");
          if (!effects.size && after.focus && after.focus !== before.focus && after.focusBt !== String(b.i)) effects.add("focus");
          // Already the chosen tab, view or filter: clicking it again rightly does nothing.
          if (!effects.size && before.current) effects.add("current");
          if (!effects.size) effects.add("none");
          const got = [...effects].sort();
          found.set(key, { where: id, name: b.name, effects: got, at: { win: pl.win, search: pl.search, mock: pl.mock, route: pl.route, steps: pl.steps } });
          const errs = p.errors.slice(errsBefore);

          const want = manifest[key];
          let bad = "";
          if (errs.length) bad = "error on click: " + errs[0];
          else if (!want && !update) bad = "new button with no entry in tests/buttons.json";
          else if (want && !update && JSON.stringify(want.effects) !== JSON.stringify(got))
            bad = `expected ${want.effects.join(", ")}; got ${got.join(", ")}`;
          else if (got[0] === "none" && got.length === 1 && !want?.why) bad = 'does nothing visible (add a "why" in tests/buttons.json if that is right)';
          if (bad) problems.set(key, bad);
          lines.push(`${bad ? "✗" : "✓"} ${b.role} "${b.name}" → ${got.join(", ")}${bad ? `   ← ${bad}` : ""}`);
        }
        t.note(lines.join("\n"));
        const failed = lines.filter((l) => l.startsWith("✗"));
        ok(failed.length === 0, `${failed.length} of ${keys.length} button(s) failed:\n` + failed.join("\n"));
      },
      p,
    );
  }
  for (const p of pages.values()) await p.close();

  // Listed buttons the crawl no longer finds.
  const gone = Object.keys(manifest).filter((k) => !found.has(k));
  await R.test("Every listed button still exists", "Buttons in tests/buttons.json that the crawl did not find.", async (t) => {
    if (gone.length) t.note(gone.join("\n"));
    ok(update || gone.length === 0, `${gone.length} listed button(s) were not found:\n${gone.join("\n")}\nIf they were removed on purpose, run: node tests/run.mjs buttons --update`);
  });

  // Labels in the source the crawl never saw: places it can't reach by clicking.
  await R.test("Source labels the crawl did not reach", "aria-labels written in src/ on buttons that no crawled button has. For information: these need a way in for the crawl or a flow test.", async (t) => {
    const names = new Set([...found.values()].map((f) => f.name));
    const missing = new Set();
    const walk = (d) => {
      for (const e of fs.readdirSync(d, { withFileTypes: true })) {
        const f = path.join(d, e.name);
        if (e.isDirectory() && e.name !== "test" && e.name !== "bindings") walk(f);
        else if (/\.tsx$/.test(e.name)) {
          const src = fs.readFileSync(f, "utf8");
          for (const m of src.matchAll(/<button[^>]*?aria-label="([^"{]+)"/gs)) if (!names.has(m[1])) missing.add(`${m[1]}  (${path.relative(ROOT, f)})`);
        }
      }
    };
    walk(path.join(ROOT, "src"));
    t.note(`${found.size} buttons found and clicked in ${seenPlaces.size} places.\n${missing.size} labelled buttons in the source were not reached:\n` + [...missing].sort().join("\n"));
  });

  if (update) {
    const out = {};
    for (const k of [...found.keys()].sort()) {
      const f = found.get(k);
      out[k] = { where: f.where, effects: f.effects, ...(manifest[k]?.why ? { why: manifest[k].why } : {}), at: f.at };
    }
    fs.writeFileSync(MANIFEST, JSON.stringify(out, null, 2) + "\n");
    console.log(`buttons: wrote ${found.size} entries to ${path.relative(ROOT, MANIFEST)}`);
  }
}
