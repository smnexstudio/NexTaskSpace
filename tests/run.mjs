// Browser tests for NexTaskSpace: the real React frontend in a headless
// browser against a fake backend (tests/lib/mock.js).
//
//   node tests/run.mjs                    every suite (pnpm e2e)
//   node tests/run.mjs flows visual       chosen suites
//   node tests/run.mjs visual --update    accept new screenshots
//   node tests/run.mjs buttons --update   accept the current button list
//
// Needs Microsoft Edge, or Chrome with E2E_CHANNEL=chrome. Writes an HTML
// report with screenshots to e2e-report/ and exits 1 if any test failed.
import buttons from "./buttons.mjs";
import faults from "./faults.mjs";
import flows from "./flows.mjs";
import { launchBrowser, newContext, Runner, startServer } from "./lib/harness.mjs";
import memory from "./memory.mjs";
import visual from "./visual.mjs";

const SUITES = { flows, visual, buttons, faults, memory };
const args = process.argv.slice(2);
const update = args.includes("--update");
const names = args.filter((a) => !a.startsWith("--"));
for (const n of names) if (!SUITES[n]) throw new Error(`Unknown suite ${n}. Suites: ${Object.keys(SUITES).join(", ")}`);
const chosen = names.length ? names : Object.keys(SUITES);

const stop = await startServer();
const browser = await launchBrowser();
const R = new Runner();
try {
  for (const name of chosen) {
    const ctx = await newContext(browser);
    try {
      await SUITES[name](R, ctx, { update });
    } catch (e) {
      // A suite that stops half way still reports what it did.
      if (!R.cur) R.suite(name);
      await R.test(`${name} stopped`, "The suite hit an error outside a test.", () => {
        throw e;
      });
    }
    await ctx.close();
  }
} finally {
  await browser.close();
  stop();
}
const failed = R.report("NexTaskSpace – browser test report");
process.exit(failed ? 1 : 0);
