// Shared parts of the browser tests: the dev server, the browser, the fake
// backend, a small test runner and the HTML report.
import { chromium } from "playwright-core";
import fs from "node:fs";
import path from "node:path";
import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";

export const TESTS = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
export const ROOT = path.dirname(TESTS);
export const OUT = path.join(ROOT, "e2e-report");
export const MOCK = path.join(TESTS, "lib", "mock.js");
const PORT = Number(process.env.E2E_PORT ?? 1420);
export const BASE = `http://localhost:${PORT}/`;

async function up() {
  try {
    return (await fetch(BASE)).ok;
  } catch {
    return false;
  }
}

/** Uses a running dev server on the port, or starts one. Returns a stop function. */
export async function startServer() {
  if (await up()) return () => {};
  const vite = spawn(process.execPath, [path.join(ROOT, "node_modules/vite/bin/vite.js"), "--port", String(PORT), "--strictPort"], {
    cwd: ROOT,
    stdio: "ignore",
  });
  for (let i = 0; i < 60 && !(await up()); i++) await new Promise((r) => setTimeout(r, 500));
  if (!(await up())) {
    vite.kill();
    throw new Error("dev server did not start");
  }
  return () => vite.kill();
}

/** Edge by default; E2E_CHANNEL=chrome (as CI does) to use Chrome. */
export function launchBrowser() {
  return chromium.launch({ channel: process.env.E2E_CHANNEL ?? "msedge" });
}

/**
 * A browser context that only reaches the local dev server. Anything else is
 * blocked: the app never loads from the internet, and some security software
 * injects its own scripts into every page (one held on to every text field
 * it saw, which looked like a memory leak in the app).
 */
export async function newContext(browser, options = {}) {
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, ...options });
  await ctx.route(
    (url) => !/^(localhost|127\.0\.0\.1)$/.test(url.hostname) && /^https?:$/.test(url.protocol),
    (route) => route.abort(),
  );
  return ctx;
}

/**
 * A page running the app against the fake backend. `search` opens another
 * window kind (?window=note&id=n1), `mock` passes options to the backend.
 */
export async function appPage(ctx, { search = "", mock = {}, wait = "text=Today's focus" } = {}) {
  const p = await ctx.newPage();
  p.setDefaultTimeout(5000);
  // A cold dev server compiles the app on first load.
  p.setDefaultNavigationTimeout(30000);
  p.errors = [];
  p.on("pageerror", (e) => p.errors.push("pageerror: " + e.message));
  p.on("console", (m) => {
    if (m.type() === "error" && !/Failed to load resource/.test(m.text())) p.errors.push(m.text());
  });
  await p.addInitScript((o) => {
    window.__MOCK_OPTS = o;
  }, mock);
  await p.addInitScript({ path: MOCK });
  await p.goto(BASE + search);
  if (wait) await p.waitForSelector(wait);
  return p;
}

export const ok = (c, m) => {
  if (!c) throw new Error("Assertion failed: " + m);
};

/** Collects suites and tests for the report. */
export class Runner {
  constructor() {
    this.suites = [];
    this.cur = null;
    this.n = 0;
    fs.rmSync(OUT, { recursive: true, force: true });
    fs.mkdirSync(path.join(OUT, "img"), { recursive: true });
  }
  suite(name, note = "") {
    this.cur = { name, note, tests: [] };
    this.suites.push(this.cur);
  }
  /** Saves a screenshot (or PNG bytes) into the report; returns its path. */
  image(label, bytes, t) {
    const f = `img/${String(++this.n).padStart(3, "0")}.png`;
    fs.writeFileSync(path.join(OUT, f), bytes);
    t?.shots.push({ f, label });
    return f;
  }
  async test(name, desc, fn, page) {
    const t = { name, desc, status: "pass", error: null, notes: [], shots: [], ms: 0 };
    const t0 = Date.now();
    this.cur.tests.push(t);
    t.shot = async (label, pg = page) => this.image(label, await pg.screenshot(), t);
    t.note = (s) => t.notes.push(s);
    try {
      await fn(t);
    } catch (e) {
      t.status = "fail";
      t.error = String(e?.message ?? e).split("\n").slice(0, 12).join("\n");
      try {
        if (page && !page.isClosed()) await t.shot("State at failure");
      } catch {}
    }
    t.ms = Date.now() - t0;
    console.log(t.status.toUpperCase(), `[${this.cur.name}]`, name, t.error ? "\n   " + t.error.split("\n").join("\n   ") : "");
    return t;
  }
  get all() {
    return this.suites.flatMap((s) => s.tests);
  }
  report(title) {
    const all = this.all;
    const pass = all.filter((x) => x.status === "pass").length;
    const fail = all.length - pass;
    fs.writeFileSync(path.join(OUT, "results.json"), JSON.stringify(this.suites, null, 1));
    const esc = (s) => String(s).replace(/[&<>]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" })[c]);
    const html = `<!doctype html><meta charset=utf-8><title>${esc(title)}</title><meta name=viewport content="width=device-width,initial-scale=1">
<style>:root{font-family:system-ui,Segoe UI,sans-serif;color:#1c1c28}body{margin:0;background:#f4f4f7}header{background:#1c1c28;color:#fff;padding:32px 6vw}h1{margin:0 0 6px;font-size:26px}header p{margin:0;opacity:.7}
main{max-width:1100px;margin:0 auto;padding:24px 20px 60px}.sum{display:flex;gap:14px;margin:-34px 0 24px;flex-wrap:wrap}.card{background:#fff;border-radius:10px;padding:16px 22px;box-shadow:0 1px 3px #0002;flex:1}.card b{font-size:28px;display:block}
.pass b{color:#0e9f6e}.fail b{color:#d6293e}h2{margin:32px 0 6px;font-size:18px}.snote{color:#555;font-size:13px;margin:0 0 10px}.t{background:#fff;border-radius:10px;margin-bottom:12px;box-shadow:0 1px 3px #0002;overflow:hidden}
.t>summary{padding:14px 18px;cursor:pointer;display:flex;gap:12px;align-items:center;list-style:none}.badge{font:600 11px sans-serif;padding:3px 8px;border-radius:99px;color:#fff;background:#0e9f6e}.badge.fail{background:#d6293e}
.t .ms{margin-left:auto;color:#888;font-size:12px}.body{padding:0 18px 18px}.desc{color:#555;margin:0 0 12px}.err{background:#fde8ea;color:#8a1626;padding:10px 12px;border-radius:6px;font:12px monospace;white-space:pre-wrap;margin-bottom:12px}
.notes{font:12px monospace;white-space:pre-wrap;background:#f4f4f7;padding:10px 12px;border-radius:6px;margin-bottom:12px}
.shots{display:grid;grid-template-columns:repeat(auto-fill,minmax(320px,1fr));gap:14px}figure{margin:0}figure img{width:100%;border:1px solid #ddd;border-radius:6px;display:block;cursor:zoom-in}figcaption{font-size:12px;color:#555;margin-top:4px}
#lb{position:fixed;inset:0;background:#000d;display:none;align-items:center;justify-content:center;z-index:9}#lb img{max-width:96vw;max-height:96vh}#lb.on{display:flex}</style>
<header><h1>${esc(title)}</h1><p>${new Date().toLocaleString()} · ${esc(process.env.E2E_CHANNEL ?? "msedge")} (headless) · ${process.platform}</p></header>
<main><div class=sum><div class=card><span>Total</span><b>${all.length}</b></div><div class="card pass"><span>Passed</span><b>${pass}</b></div><div class="card fail"><span>Failed</span><b>${fail}</b></div><div class=card><span>Screenshots</span><b>${all.reduce((a, x) => a + x.shots.length, 0)}</b></div></div>
${this.suites
  .map(
    (s) =>
      `<h2>${esc(s.name)}</h2>${s.note ? `<p class=snote>${esc(s.note)}</p>` : ""}${s.tests
        .map(
          (t) =>
            `<details class=t ${t.status === "fail" ? "open" : ""}><summary><span class="badge ${t.status}">${t.status.toUpperCase()}</span><b>${esc(t.name)}</b><span class=ms>${t.ms} ms</span></summary><div class=body><p class=desc>${esc(t.desc)}</p>${t.error ? `<div class=err>${esc(t.error)}</div>` : ""}${t.notes.length ? `<div class=notes>${esc(t.notes.join("\n"))}</div>` : ""}<div class=shots>${t.shots.map((x) => `<figure><img loading=lazy src="${x.f}" alt="${esc(x.label)}"><figcaption>${esc(x.label)}</figcaption></figure>`).join("")}</div></div></details>`,
        )
        .join("")}`,
  )
  .join("")}
</main><div id=lb onclick="this.classList.remove('on')"><img></div><script>document.querySelectorAll('figure img').forEach(i=>i.onclick=()=>{lb.querySelector('img').src=i.src;lb.classList.add('on')})</script>`;
    fs.writeFileSync(path.join(OUT, "index.html"), html);
    console.log(`\n${pass}/${all.length} passed → ${path.join(OUT, "index.html")}`);
    return fail;
  }
}
