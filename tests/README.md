# Tests

Where each kind of test lives and how to run it.

| Kind | Where | Run |
| ---- | ----- | --- |
| Rust unit tests | beside each module (`src-tauri/src/**/tests.rs`, `#[cfg(test)]`) | `cargo test --all-targets` in `src-tauri` |
| Rust memory test | `src-tauri/tests/memory.rs` | part of `cargo test`; alone: `cargo test --test memory -- --nocapture` |
| UI unit and component tests | `src/test/*.test.ts(x)` | `pnpm test` |
| User flows | `tests/flows.mjs` | `pnpm e2e:flows` |
| Screenshot comparison | `tests/visual.mjs`, references in `tests/visual/` | `pnpm e2e:visual` |
| Every button | `tests/buttons.mjs`, list in `tests/buttons.json` | `pnpm e2e:buttons` |
| Backend faults | `tests/faults.mjs` | `pnpm e2e:faults` |
| Frontend memory | `tests/memory.mjs` | `pnpm e2e:memory` |

`pnpm e2e` runs all five browser suites. They are not run in CI.

## The browser tests

They run the real frontend in headless Microsoft Edge (or Chrome:
`E2E_CHANNEL=chrome`) against a fake backend, `tests/lib/mock.js`, which
holds a small workspace in memory. The Rust side is not involved; its own
tests cover it. A dev server starts on port 1420 unless one is running.

Each run writes `e2e-report/index.html` with every result and screenshot, and
exits with 1 if anything failed. The browser only loads from the dev server:
everything else is blocked, so other software can't add scripts to the pages.

### Screenshot comparison

Screens are compared with reference images in
`tests/visual/<platform>-<browser>/`, with the clock frozen at a fixed date.
A screen whose pixels differ by more than 0.2% fails, and the report shows the
reference, the new screenshot and the changed pixels in red. A screen with no
reference saves one and passes.

After an intended change to the look, check the report, then accept the new
screenshots:

```bash
node tests/run.mjs visual --update
```

References are made per platform and browser, since fonts render differently.

### Every button

The crawl starts on Today, the sticky-note window, the quick-capture window
and the welcome screen. It lists every visible button, menu item, tab, switch
and link, and clicks each one on a freshly loaded page. A click that opens a
screen, dialog or menu adds that place, so the crawl reaches everything a
person can reach by clicking.

Each button's effects are compared with its entry in `tests/buttons.json`:
the screen it goes to, the dialog or menu it opens or closes, the backend
calls it makes, whether it toggles or changes the page. The test fails when:

- a button has no entry (a new button must be checked before it ships);
- a button's effects differ from its entry;
- a click causes an error, or does nothing visible;
- a listed button no longer exists.

After checking a new or changed button by hand, accept the current list:

```bash
node tests/run.mjs buttons --update
```

A button that rightly does nothing visible needs a `"why"` in its entry.
Names are normalised: task titles and project names become `{data}`, keys like
WEB-2 become `{key}` and numbers `#`, so one entry covers a button on every
task. The report also lists labelled buttons in `src/` that the crawl never
reached. Those need a way in for the crawl, or a flow test.

### Faults

What the interface does when the backend breaks. The fake backend can make
any call fail or answer slowly (`window.__FAULTS`, or `faults` in the mock
options), and the suite uses the button list to find every place to try:

- **Every action fails.** Each button in `tests/buttons.json` that calls the
  backend is clicked while that call fails. The app must stay up, say what
  went wrong, keep an open form open (so nothing typed is lost), and do the
  action when clicked again once the backend works.
- **Every screen fails to load.** Each screen is opened while every read
  fails. It must say so, not look like an empty workspace, and show its
  content once the backend works again.
- **Start-up.** The main window, the sticky-note window and the quick-capture
  window start with the backend failing. None may be blank or silent.
- **Double clicks.** Buttons that create something are clicked twice while the
  backend takes 1.5 s. Nothing may be created twice.

A new button that calls the backend is covered as soon as it is in
`tests/buttons.json`.

### Memory

Opens and closes screens, dialogs and a note window hundreds of times. After
forcing garbage collection it reads the JS heap, DOM nodes and event
listeners at three checkpoints, and fails if any keeps growing. Set
`E2E_MEMORY_ROUNDS` for longer runs.

The Rust memory test does the same for long runs of writes, syncs between two
databases, and backups, counting the Rust heap and SQLite's own memory.
