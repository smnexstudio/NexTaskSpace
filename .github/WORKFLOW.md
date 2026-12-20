# How changes and releases work

`main` is the only long-lived branch, and it is always ready to release. Every change reaches it through a
pull request that has passed the tests.

```
feature/x ──PR──▶ main          tests run, results comment, merge when green
release/1.0.1 ──PR──▶ main      version bump; tests run
     merge ──▶ tests ──▶ ⏸ your approval ──▶ build ──▶ draft release ──▶ you publish (creates the tag)
```

## Making a change

1. Branch off `main`: `git switch -c feature/short-name main`.
2. Commit, push the branch and open a pull request into `main`.
3. **CI** ([ci.yml](workflows/ci.yml)) runs the tests ([tests.yml](workflows/tests.yml)): version check, Rust
   format, clippy, Rust tests, UI tests, type check and build. Every check runs even if one fails. The results
   appear as one comment on the pull request, updated on each push.
4. When the check is green, merge with **Squash and merge**. Keep the branch: its own commits show how the
   change was made, step by step, which the single squashed commit on `main` doesn't.

The end-to-end suites (`pnpm e2e`) don't run in CI. Run them on your computer before a release.

## Releasing

1. Branch off `main`: `git switch -c release/1.0.1 main`.
2. Change `version` in `src-tauri/Cargo.toml`, the only place the version lives. Build or test once so
   `Cargo.lock` follows (`cargo check` in `src-tauri`), then commit both files. Add any last fixes.
3. Open a pull request into `main`. The tests run as for any change, and fail if `Cargo.lock` wasn't updated.
4. Merge it. **Release** ([release.yml](workflows/release.yml)) sees that the version changed, runs the tests
   again, then **waits for your approval**: open the run in the Actions tab and choose **Review deployments ›
   Approve and deploy**.
5. Once approved, it builds the Windows and Linux installers and creates a **draft** release `v1.0.1` with
   `SHA256SUMS`.
6. Check the draft under Releases, edit the notes, and choose **Publish release**. Publishing creates the tag
   `v1.0.1` on the merged commit.

A merge that changes `Cargo.toml` without changing the version (a dependency update) doesn't release. To try a
build without releasing, run **Actions › Release › Run workflow**: it skips the approval and keeps the
installers as workflow artifacts.

## One-time GitHub settings

**Release approval** (Settings › Environments › New environment):

- Name it `release`, exactly.
- Tick **Required reviewers** and add yourself. Leave **Prevent self-review** off, or you can't approve your
  own release.
- Optionally, under **Deployment branches and tags**, choose **Selected branches** and add `main`.

Required reviewers are available on public repositories on every plan. For a private repository it depends on
your GitHub plan. Without it the build starts as soon as the tests pass, and the draft release is still your
check before anything is public.

**Protect `main`** (Settings › Rules › Rulesets › New branch ruleset, target the default branch):

- **Restrict deletions** and **Block force pushes**.
- **Require a pull request before merging**, with **0** required approvals. GitHub doesn't let you approve your
  own pull request, so requiring one would block every merge. Under allowed merge methods, keep **Squash**.
- **Require status checks to pass**: add **CI / Tests** (it can be picked after CI has run once). Tick
  **Require branches to be up to date before merging**.

**Merging** (Settings › General › Pull Requests): allow **squash merging** only, and leave **Automatically
delete head branches** off, so merged branches stay to look back at.
