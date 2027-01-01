# Contributing

This repository is owner-maintained and follows `docs/HOUSE_RULES.md` (Vibe edition v1.12) plus the
repo-specific rules in `AGENTS.md`.

## Workflow

- Pick the first row not marked `DONE` in `docs/TASKS.md`; only one row is `DOING` at a time.
- Branch: `<type>/tNNN-<slug>` (`feat|fix|docs|chore|test|perf|refactor|ci|art`), lowercase `t`.
- Commits: `<type>(<scope>): imperative summary` — no trailing period, no `wip`, no `Co-Authored-By` or other
  AI-attribution trailers.
- One row = one branch = one PR. The agent opens the PR; the owner merges (squash). The agent never pushes
  `main`. The owner flips the registry row to `DONE` on `main` after merge.
- PR body uses the four sections from `docs/HOUSE_RULES.md` §6: What changed, Yellow-light choices made,
  Risk / rollback / new deps, Verified.

## Checks

- Run `cargo run -p xtask -- verify` before pushing; CI runs the same command as the required `verify` job.
- Behaviour changes need a failing test first (L04); docs-only and pure styling edits are exempt.
- Never commit secrets, tokens, `/home/...` or other machine paths (L15, L17).
- New dependencies must already be approved in `AGENTS.md` (or get an explicit owner yes) and are logged in
  the PR body with name + licence (L18).

## Language

Repository docs, commit messages, PRs and gate output are English. User-facing product text and reports to
the owner are Vietnamese.
