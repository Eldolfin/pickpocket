# Working on video-to-tab

Project memory for coding agents: how work on this repo is organised. Keep it short and
up to date.

## Shipping: the local always-on instance

- The user uses the app at http://localhost:8737, served by the local Docker Swarm stack
  `vtt` ([deploy/local](deploy/local/README.md)). It follows `master` on its own: a
  launchd watcher builds every new `master` commit and rolls it out blue/green (new
  container must pass `/api/health` before it replaces the old one, else automatic
  rollback). Merged to `master` = deployed a few minutes later.
- So `master` must always build and run. Never push something to `master` that wasn't
  checked (see below). Check a deploy with `tail ~/.local/share/video-to-tab/deploy.log`
  and `docker service ps vtt_app`.
- Don't run other servers on port 8737. Songs of the instance live in
  `~/.local/share/video-to-tab/work`; don't touch them in tests.

## Parallel work with sub-agents

- Issues are done in small waves (4-6 agents max: the machine is a 6-core / 8 GB Mac),
  ordered by dependencies: cross-cutting changes (restyles, editor rewrites, shared API
  changes) first and alone, then independent issues in parallel. Issues that touch the
  same files go in different waves.
- The Rust code is one crate per feature (`crates/vtt-*`, table in the README): an issue
  usually touches one or two crates. Keep new code in the crate of its feature rather
  than in `vtt-pipeline` or `vtt-server`.
- One agent per issue, each in its own worktree and branch:
  `.worktrees/issue-<n>-<slug>` (from `origin/master`), launched in a Rex session (one tab
  per agent) so the user can watch. `ui/node_modules` in a worktree is a symlink to the
  shared `/Users/oscar/Code/video-to-tab-rust/ui/node_modules`.
- Agents implement, push, open a PR ("Closes #n"), write
  `DONE <pr>` to `.worktrees/.status/<branch>` and stop. They don't merge and don't
  resolve conflicts with other PRs.
- The coordinator merges: as many PRs as possible at once into a local `master`
  checkout (`.worktrees/_master`, own target dir `target-master`), resolves conflicts itself, runs the checks once on the
  combined result, rebuilds the embedded UI, pushes. Fetch each branch right before
  merging it (agents sometimes push again after saying they're done).

## Checks (GitHub Actions has no credit: validate locally, on master only)

- Agents don't build: no cargo (build/check/clippy/test) and no `npm run build` in agent
  worktrees. The machine is small (6 cores, 8 GB, little disk): parallel builds stall it
  and every worktree's `target/` costs GBs. `cargo fmt` and `cd ui && npm run check` are
  fine.
- The coordinator merges the branch into `.worktrees/_master` and compiles there with its
  warm cache (`CARGO_TARGET_DIR=target-master`): `cargo fmt --all --check`,
  `cargo clippy --all-targets -- -D warnings`, `cargo test --release`,
  `cd ui && npm run check && npm run build`. Errors go back to the agent; measurements
  agents need (accuracy, timings) are run there too. Don't share a target dir between
  worktrees (cargo can reuse artifacts built from another worktree's sources).
- `crates/vtt-server/web/` (the embedded UI build) is only committed by the coordinator
  on `master`, after merging; PRs must not change it (it's the main source of conflicts).
- Keep PR diffs focused on their issue: no drive-by refactors or reformatting.
