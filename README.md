# felinum-workspace

> About: Linux-only orchestrator for external coding-agent CLIs — it keeps the plan, issues single-writer
> leases, forces every handoff through a decision, and lets external agent CLIs do the real work.

A Rust monorepo (sidecar + workspace crates) with a Tauri 2 + React 19 desktop app. Status: **wire, shell
and the machine lane** — governance, the gate and CI are in place; the `protocol` crate holds the NDJSON wire
(events, framing, golden-byte fixtures, handoff objects) and declares what one run block leaves behind
(`SessionRecord`, whose store schema is written down in [docs/status.md](docs/status.md)); `process-tree` and
`supervisor` decide how a child is started and stopped — its own process group, an environment it was given
rather than inherited, one sidecar per user and one per workspace, and the sequence is written up in
[docs/how-it-runs.md](docs/how-it-runs.md); `runtime` is the sidecar itself — it starts one external agent
over ACP, folds what that agent reports into the framed events, and answers either a person in a terminal or
a parent process on stdin; `desktop/` renders the interface against mock data and does not spawn the sidecar
yet. The roadmap lives in
[docs/TASKS.md](docs/TASKS.md) and the full spec in [docs/SPEC.md](docs/SPEC.md).

## Promises

| Promise | Scope | Meaning |
|---|---|---|
| No handoff without a decision | whole product | `HandoffCard` is a wire type, not prompt text — the gate decodes every committed handoff frame through that type and refuses a card that turns up inside prompt text. Approvals are grouped at plan/DAG level. |
| Secrets do not cross the bridge unless allowed | whole product | Children get an env allowlist, not the parent's env — `supervisor` clears the environment and re-applies the resolved names, and `FELINUM_*` never crosses in either direction. Does not claim to block an external CLI from reading files on its own. |
| Every path stays inside the workspace | native lane only | Symlinks resolved, jailed to root. External-lane cards state `jail: non-enforced`. |
| Remote egress is fail-closed | native lane only | Resolve-once DNS policy. External-lane cards state `egress: provider-managed`. |

External lanes are a different trust model, not "degraded mode". Promises 3 and 4 are enforced by the native
lane only and are labelled as such wherever they appear.

## Requirements

- Linux only (Arch or Debian/Ubuntu). No Windows/macOS support.
- Rust toolchain (repo gates run on stable; every crate declares a `rust-version` floor and the gate measures
  it against what the root `Cargo.lock` resolved — `docs/SPEC.md` §1).
  Locally verified with `rustc 1.101.0` / `cargo 1.101.0` on Arch Linux (2027-01-01).
- Tauri 2 Linux prerequisites (needed once the native shell lands in `desktop/src-tauri`):
  Arch `webkit2gtk-4.1`, `libsoup3`, `gtk3`, `pkgconf`;
  Debian/Ubuntu `libwebkit2gtk-4.1-dev`, `libjavascriptcoregtk-4.1-dev`, `libsoup-3.0-dev`, `libgtk-3-dev`,
  `libglib2.0-dev`.
- Node.js and npm for the `desktop/` build and the frontend gate step (verified locally with Node
  `v26.15.1`, npm `12.2.3`).
- No model requirement to start; an external agent CLI signed in on the machine is enough.

## Quickstart

```sh
git clone https://github.com/Duzng510/felinum-workspace.git
cd felinum-workspace
npm --prefix desktop ci
cargo run -p xtask -- verify
```

`cargo run -p xtask -- verify` prints one line per gate check, then a `GATE: PASS|FAIL` verdict, and CI runs
the same command. The frontend lines drive `desktop/`, so they need the install above; without it the gate
says so instead of passing quietly. To open the interface:

```sh
npm --prefix desktop run dev
```

`desktop/` is a mock-data shell — every panel renders from data whose types come from
`cargo run -p xtask -- ts-types`, and no sidecar process is spawned yet. To drive an agent from a terminal:

```sh
cargo build -p runtime --bin felinum-sidecar
target/debug/felinum-sidecar --help   # the switches this build takes
```

The sidecar looks the driver up on `PATH`, or runs the one named by `--program`; the `ready` line prints the
protocol revision the driver actually agreed to, so a mismatch is visible rather than silent. What each
supported driver really does on this machine is recorded in [docs/external-backends.md](docs/external-backends.md).

## Configuration

The sidecar takes switches, not a config file: `--backend <name>`, `--program <path>`, `--serve`, and a
positional workspace directory. Two variables already carry meaning:
`XDG_STATE_HOME`, falling back to `HOME`, locate the state directory the instance and workspace locks live
in (`docs/how-it-runs.md`), and no `FELINUM_*` name ever reaches a child process — the environment a child
starts with is cleared and rebuilt from an allowlist of names. The rest of the env contract arrives with its
crates and is documented in `docs/SPEC.md` §2 and §5 (`FELINUM_SKILLS_DIR`, `FELINUM_MCP_MANIFEST`,
`FELINUM_AGENT_BIN`). Do not commit secrets or machine paths; the gate scans tracked files (L17).

## Check command

```sh
cargo run -p xtask -- verify
```

CI runs the same command in its single required `verify` job. Work is tracked one row per branch per PR in
[docs/TASKS.md](docs/TASKS.md); contribution rules are in [CONTRIBUTING.md](CONTRIBUTING.md).

## Licence

All Rights Reserved. See [LICENSE](LICENSE). This repository is public but not open-source licensed.
