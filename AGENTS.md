# AGENTS.md

- **Edition:** `vibe` (`HOUSE_RULES_VIBE.md` v1.12)
- **Profile:** `CLI / script` (sidecar) + `UI app (web / desktop)` (`desktop/`) + `Library / package`
- **Host / OS / Shell:** Linux only — Arch Linux · zsh locally, GitHub Actions Linux runner in CI
- **Merge method:** squash
- **Check command:** `cargo run -p xtask -- verify`
- **Language:** repo docs, commits, PRs, identifiers and gate output in English; user-facing product/UI text and owner reports in Vietnamese
- **Commit attribution:** `Co-Authored-By` and any AI-attribution trailers are forbidden

## Authority and repo deviations

`docs/HOUSE_RULES.md` is the verbatim copy of house rules Vibe v1.12 (pinned version: 1.12). This file
overrides it except for the hard lines. `docs/SPEC.md` is the product and roadmap spec; its §8 holds the
open owner decisions.

- The gate is `cargo run -p xtask -- verify`, not `tools/verify.sh`. CI runs the same command as one
  required `verify` job.
- Repo machine laws are numbered `#1`–`#14` in `xtask/src/laws.rs`. Shared house laws keep their own IDs
  (`L02`–`L21`, `L24-lite`, `L25`). Never cite one numbering for the other.
- Gate checks report only `PASS`, `FAIL`, or `SKIP (<reason>)`. Allowed reasons: `SKIP (<Tnnn> chưa DONE)`
  (read from a row's `Status` in `docs/TASKS.md`), `SKIP (pre-init)` (repo has no commit yet; verdict
  `GATE: SKIP (pre-init)`, exit 2), `SKIP (chưa đo)` (reference number not yet measured, L25).
- Verdict lines are literal contracts: `GATE: PASS (<a> pass, <s> skip)` exit 0,
  `GATE: FAIL (<N> check(s) failed, <a> pass, <s> skip)` exit 1, `GATE: SKIP (pre-init)` exit 2.
  Exit codes are allocated at T002; no other code may be returned before they are defined there.
- One row = one branch = one PR (`<type>/tNNN-<slug>`). Only one row is `DOING` at a time. The owner
  flips a row to `DONE` on `main` after merge; the agent never pushes to `main`. PR bodies use the four
  sections from `docs/HOUSE_RULES.md` §6.
- `docs/TASKS.md` is the registry: exactly four columns `ID`, `Task`, `Status`, `Notes/PR`; statuses
  `TODO | DOING | DONE | DROPPED`.
- External agent lanes are not "degraded mode": their cards carry `jail: non-enforced` and
  `egress: provider-managed`.
- Licence is All Rights Reserved, not MIT. Law #14 scans dependencies only.
- The repository is Linux-only: no Windows/macOS builds, CI jobs, or support paths.

## Machine laws (`xtask/src/laws.rs`)

| Law | Rule | Effective from |
|---|---|---|
| #1 | Linux-only platform adapters: scan the closed tree list (`protocol/src`, `tool-runtime/src`, `provider-plane/src`, `runtime/src`, `supervisor/src`, `process-tree/src`, `xtask/src`, `desktop/src-tauri/src`, `fuzz/src`), `OS_ALLOWED` two-way, and no `#[cfg]` for non-Linux targets | T010 (`#[cfg]` half), T022 (`OS_ALLOWED` half) |
| #2 | Non-async `#[tauri::command]` must not call `blocking_*`; `async fn` commands are allowed | T032 |
| #3 | Prompt pin: hash `TOOLS_JSON` + head `CHAT_RULES` into `tools/prompt_pin.txt`; the prefix stays byte-identical so providers reuse cache | T020 |
| #4 | Python-free: any `.py` file fails the gate. The only possible exception is a Python server under `mcp/<server>/` — pending owner | T002 |
| #5 | Registry table shape: `docs/TASKS.md` read on the working tree has exactly four columns `ID`, `Task`, `Status`, `Notes/PR`; `Status` in `{TODO, DOING, DONE, DROPPED}`; a `DONE` row carries `PR #N` (or `@ <sha>` when no PR exists) in `Notes/PR`; pre-init is `SKIP (pre-init)` | T002 |
| #6 | One instance: `tauri_plugin_single_instance::init` must be registered | T032 |
| #7 | Wire corpus: each drivable backend needs `fixtures/<backend>/MANIFEST.json` plus a ledger of `kept`/`bytes`/`sha256`; one JSON value per line; no home path/credential/token in bytes; committed frames are immutable | T014 |
| #8 | Panic ratchet: `.unwrap()` outside `#[cfg(test)]` needs a row count in `PANIC_DEBT`; removing an unwrap must lower the row in the same commit | T002 |
| #9 | Tool surface: name-lists match; LLM-facing tools are separated from host-internal ones; a row without an arm fails | T018 |
| #10 | Manifest floors: `rust-version` matches the single root `Cargo.lock`; graded crates come from the closed `MSRV_CRATES` (two-way against `[workspace] members`); a floor below the resolved closure, below a path dependency, or missing on a member fails | T008 |
| #11 | Catalog budget: each `TOOLS_JSON` entry is ≤ 520 serialized bytes (reference number, unmeasured); real headroom stays unmeasured; catalog is never loaded into an external CLI's context | T020 |
| #12 | Palette pin: every `--color-` token is hashed into `tools/theme_pin.txt` | T006 |
| #13 | Handoff is a wire type (`HandoffCard` / `TeamPlanDag`), not prompt text: frames under `HANDOFF_TREE` must decode and validate through `protocol` itself, and a card payload inside a `PROMPT_SURFACES` file is a finding | T007 |
| #14 | Dependency licence allowlist: exact SPDX match, parser understands `OR`/`AND`/parentheses; `GPL`/`LGPL`/`AGPL`/`MPL` fail only when no valid `OR` branch remains. Allowed IDs: `MIT`, `Apache-2.0`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `Unicode-3.0`, `Zlib`, `CC0-1.0`, `Unlicense`; anything else fails | T002 |

Law data names and their first owning rows live in `docs/SPEC.md` §4. Numbers still unmeasured belong in
`docs/status.md`, not in code comments.

## Layout and dependency direction

Workspace members live at the repo root; `mcp/` and `skills/` are repo assets, not workspace members. Crate
dependencies follow the direction below (internal crates only):

| Crate | Internal dependencies |
|---|---|
| `process-tree` | none — leaf |
| `protocol` | none — leaf; no async runtime, TLS, or fs |
| `supervisor` | `process-tree` |
| `tool-runtime` | `protocol`, `process-tree` |
| `provider-plane` | `protocol` |
| `runtime` | `protocol`, `tool-runtime`, `provider-plane`, `supervisor`, `process-tree` |
| `xtask` | all crates for build/verify only (never shipped into sidecar) |
| `desktop/src-tauri` | `protocol` via path dependency only |
| `fuzz` | path dependencies into the crates it fuzzes; no new crates.io dependencies |

Invariants:
- `desktop/src` never touches filesystem, shell, or secrets — only Tauri commands and the NDJSON contract.
- OS primitives live only in `supervisor/src/platform/` or `process-tree/`.
- Law #1 scans the closed tree list above; `mcp/**`, `skills/**`, `bench/**`, and `desktop/src` are
  explicitly excluded.
- `mcp/` servers carry their own lockfiles and builds; `skills/` is text only (`skills/<pack>/<name>/SKILL.md`).
  Crates locate them via relative root paths or `FELINUM_SKILLS_DIR` / `FELINUM_MCP_MANIFEST`.
- `protocol` is checked per-crate (`cargo check -p protocol`) so workspace feature unification cannot pull
  `rusqlite`, `rustls`, `rayon`, or `notify` into its tree.
- New folders are born with their first real file; no `.gitkeep`.

Runtime paths:
- Sidecar binary is looked up next to the executable or via `FELINUM_AGENT_BIN`; missing both is an error.
- `./dev.sh` builds the sidecar then runs `tauri dev` (lands with T034).

## Commands

- `cargo run -p xtask -- verify` — the gate verdict: one line per check, then `GATE: PASS|FAIL`, exit 0 pass,
  1 fail, 2 `GATE: SKIP (pre-init)`.
- `cargo run -p xtask -- laws` — each law with its owner row and effective status (`OK`, or the skip reason
  naming the row). Catalog-pin rewriting (`--write`) lands with the catalog law.
- `cargo run -p xtask -- build-sidecar --stage --release` — stdout is only the absolute executable path (T034).
- `cargo run -p xtask -- wire-corpus <backend>` (T014), `platform-counts <crate>` (T039),
  `ts-types [--check]` (T006), `theme-pin [--write]` (T006).
- `cargo test -p <crate>` — per-crate tests; never `cargo run` on a library crate.
- Fuzz (T037): `cargo build --release -p fuzz`, then
  `timeout 130 cargo run --release -p fuzz -- --seeds-only`.
- Node is a prerequisite only for the frontend gate step from T006. `theme-pin --write` is the only thing
  that rewrites `tools/theme_pin.txt`; an unpinned declaration reads red until a human reviews the diff.
- `ci.yml` runs `actions/setup-node` and `npm --prefix desktop ci` before the verdict, because the
  `desktop-build` line shells out to `npm --prefix desktop run build`.

## Secret and machine-path scan (L17)

Scope is the **full tracked tree read from the working tree** (`git ls-files` and each entry's contents),
not the PR diff — a leak that predates the branch still fails. It runs inside `cargo run -p xtask -- verify`
so CI and local use one command (L03), and the `verify` job runs on every PR and every push to `main`.
Checks: `secrets` (provider/forge token markers followed by a token-sized body, secret-word assignments,
private-key blocks) and `machine-paths` (`/home/`, `/Users/`, `/mnt/c/`, `/tmp/`, `/var/tmp/`,
`/private/tmp/`, `C:\`, a tracked `.env` or `.env.*` other than `.env.example`, and a `../` run that
resolves to a target name and goes deeper than the file's own directory depth). Law prose that quotes a
prefix with an ellipsis (`/home/...`) or the escape pattern itself (`` `../..` ``) names no account and no
target, so it stays clean; the scanner's own fixtures are assembled so the scan passes on itself.

## Dependency yes log

Owner yes recorded via `docs/SPEC.md` §1:

- Rust: `serde`, `serde_json` (`preserve_order`) — `xtask` reads `cargo metadata` with them and `protocol`
  frames the wire with them;
  `libc`, `rusqlite` (`bundled`), `rustls`, `ring`,
  `webpki-roots`, `regex`, `rayon`, `ignore`, `globset`, `zip`, `quick-xml`, `notify`, `keyring`
  (Secret Service), `tauri`, `tauri-plugin-dialog`, `tauri-plugin-single-instance`. Forbidden: `windows-sys`.
- Frontend runtime: `@tauri-apps/api`, `react`, `react-dom`, `mammoth`, `prismjs`, `xlsx`.
  Dev-only: `vite`, `@vitejs/plugin-react`, `tailwindcss`, `@tailwindcss/vite`, `vitest`, `jsdom`,
  `@testing-library/react`, `typescript`, `@types/*`, `@tauri-apps/cli`.
- Top-level directories approved by `docs/SPEC.md` §2: `protocol/`, `tool-runtime/`, `provider-plane/`,
  `runtime/`, `supervisor/`, `process-tree/`, `fuzz/`, `xtask/`, `desktop/`, `mcp/`, `skills/`,
  `fixtures/`, `bench/`, `tools/`, `docs/`, `.github/`.
- Adding any new crate to `[workspace] members`, dependency, or top-level directory needs explicit owner yes
  (L18; RED per house §1).

## Gate minimums by profile

- `CLI / script`: real args + exit-code tests, smoke run in a clean shell.
- `UI app (web / desktop)`: types, lint (if compatible), component smoke test, production build, bundle report.
- `Library / package`: types/build, unit tests, public export sanity check.
- Every profile: secret scan (L17) and committed lockfile where a package manager is used (L18); without a
  package manager the gate prints `SKIP (no package manager)`.

## Skill routing

- Rust workspace files (`Cargo.toml`, `*.rs`) -> `rust-quality`; lint/format/idiom quality passes only, not
  security audits.
- `AGENTS.md` and `docs/HOUSE_RULES.md` win over any skill.

## Open gaps (owner decisions)

The exhaustive list lives in `docs/SPEC.md` §8. Nothing here authorizes a silent skip; record any skip
reason in this section's exceptions list below.

- Unmeasured (`SKIP (chưa đo)` until measured): `rust-version` floors for crates that have not landed yet
  (`protocol` and `xtask` are measured from the root lockfile by law #10 since T008), catalog headroom,
  platform test counts, LOC.
- Pending owner: skill-pack identity, `mcp/mcp.json` schema, ccode binary + spawn flags, chord table;
  Python MCP servers exception (law #4 stays absolute without yes); `fuzz` and `desktop/src-tauri` workspace
  membership; `fuzz` outside `MSRV_CRATES` + `PANIC_TREES`; npm licence gate / `THIRD_PARTY_NOTICES` /
  `cargo audit`.
- Owner-decided 2027-01-02, waiting on measurement: lease TTL seconds. The recovery mechanism is locked in
  `docs/status.md` §6 and `docs/SPEC.md` §8 points at it; T013 implements it and measures the longest turn
  the TTL has to sit above.
- Office trio stays in `tool-runtime` per spec §8.
- Minimum profile floors without a gate row yet: CLI `--help` snapshot, desktop component/e2e tests, crate
  public API docs (open 2027-01-01).
- T006 prototype input: placed at `docs/prototype/felinum_v7_6.html` (owner supplied it 2027-01-02,
  ahead of the row). Measured on that file: 29 custom properties over 57 declaration lines, and no
  `--color-` token exists yet — law #12's pin starts when T006 introduces the first one.

## Exceptions

- The secret scan covers the raw forms only (markers, assignments, key blocks). Compacted, base64 and
  wrapped forms are not detected yet; `docs/SPEC.md` §T014 defers them and T017 closes the gap by opening
  all four forms.
- A tracked file that is not valid UTF-8 cannot be scanned for text patterns. The gate does not hide it:
  the `snapshot` line reports the count as `not scannable as text`, and the gap closes with the same T017
  row that adds the byte-level forms.
