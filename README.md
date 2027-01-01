# felinum-workspace

> About: Linux-only orchestrator for external coding-agent CLIs — it keeps the plan, issues single-writer
> leases, forces every handoff through a decision, and lets external agent CLIs do the real work.

A Rust monorepo (sidecar + workspace crates) with a Tauri 2 + React 19 desktop app. Status: **T001 scaffold**
— governance, registry and workspace skeleton exist; no runnable sidecar or UI yet. The roadmap lives in
[docs/TASKS.md](docs/TASKS.md) and the full spec in [docs/SPEC.md](docs/SPEC.md).

## Promises

| Promise | Scope | Meaning |
|---|---|---|
| No handoff without a decision | whole product | `HandoffCard` is a wire type, not prompt text. Approvals are grouped at plan/DAG level. |
| Secrets do not cross the bridge unless allowed | whole product | Children get an env allowlist, not the parent's env. Does not claim to block an external CLI from reading files on its own. |
| Every path stays inside the workspace | native lane only | Symlinks resolved, jailed to root. External-lane cards state `jail: non-enforced`. |
| Remote egress is fail-closed | native lane only | Resolve-once DNS policy. External-lane cards state `egress: provider-managed`. |

External lanes are a different trust model, not "degraded mode". Promises 3 and 4 are enforced by the native
lane only and are labelled as such wherever they appear.

## Requirements

- Linux only (Arch or Debian/Ubuntu). No Windows/macOS support.
- Rust toolchain (repo gates run on stable; per-crate MSRV floors are measured at T008, see `docs/SPEC.md` §1).
  Locally verified with `rustc 1.101.0` / `cargo 1.101.0` on Arch Linux (2027-01-01).
- Tauri 2 Linux prerequisites (needed once `desktop/` exists, from T006):
  Arch `webkit2gtk-4.1`, `libsoup3`, `gtk3`, `pkgconf`;
  Debian/Ubuntu `libwebkit2gtk-4.1-dev`, `libjavascriptcoregtk-4.1-dev`, `libsoup-3.0-dev`, `libgtk-3-dev`,
  `libglib2.0-dev`.
- Node.js only for the frontend gate step from T006 (verified locally with Node `v26.15.1`, npm `12.2.3`).
- No model requirement to start; an external agent CLI signed in on the machine is enough.

## Quickstart

```sh
git clone https://github.com/Duzng510/felinum-workspace.git
cd felinum-workspace
cargo run -p xtask -- verify
```

The gate is being built row by row: at T001 `xtask` is a skeleton that reports `verify` is not implemented
yet; the verdict contract lands in T002 and CI runs the same command, so a clean clone needs no extra setup
until the desktop row (T006).

## Configuration

No runtime configuration exists yet. The env contract that arrives with its crates is documented in
`docs/SPEC.md` §2 and §5 (`FELINUM_SKILLS_DIR`, `FELINUM_MCP_MANIFEST`, `FELINUM_AGENT_BIN`). Do not commit
secrets or machine paths; the gate scans tracked files (L17).

## Check command

```sh
cargo run -p xtask -- verify
```

CI runs the same command in its single required `verify` job. Work is tracked one row per branch per PR in
[docs/TASKS.md](docs/TASKS.md); contribution rules are in [CONTRIBUTING.md](CONTRIBUTING.md).

## Licence

All Rights Reserved. See [LICENSE](LICENSE). This repository is public but not open-source licensed.
