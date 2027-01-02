| ID | Task | Status | Notes/PR |
|---|---|---|---|
| T001 | Governance scaffold: AGENTS, HOUSE_RULES copy, README, CONTRIBUTING, LICENSE ARR, registry, workspace + xtask skeleton, Cargo.lock | DONE | PR #1 |
| T002 | xtask verify/laws: laws #4 #5 #8 #14, verdict and exit-code contract | DONE | PR #2 |
| T003 | CI workflow ci.yml: single required verify job, same gate command as local | DONE | PR #3 |
| T004 | protocol: event types, NDJSON, golden-byte parity, fixtures/protocol | DONE | PR #4 |
| T005 | HandoffCard + TeamPlanDag + lease/cap types; docs/orchestration.md | DONE | PR #5 |
| T006 | Clone desktop/ from prototype: Vite + React 19 + TS + Tailwind v4, mock typed via ts-types, law #12 theme pin | DONE | PR #6 |
| T007 | law #13: handoff is a declared wire type | DONE | PR #7 |
| T008 | law #10 manifest floors measured from root lockfile | DONE | PR #8 |
| T009 | Session-record schema declared before first backend; open docs/status.md | DONE | PR #9 |
| T010 | process-tree + supervisor: group kill, instance/workspace locks, env allowlist, law #1 cfg half, docs/how-it-runs.md | DONE | PR #11 |
| T011 | ACP client drives one backend + sidecar binary + serve + minimal REPL | DONE | PR #12 |
| T012 | Handoff card on REPL + batch approve at plan/DAG level | DOING | PR #13 |
| T013 | Single-writer lease gate + per work-unit cap | TODO |  |
| T014 | Wire capture + XDG session store (SQLite FTS) + law #7 + ledger writer + wire-corpus (M1) | TODO |  |
| T015 | Egress test table covering every address family, red before transport | TODO |  |
| T016 | Target pinned + resolve-once + resolved address printed on card | TODO |  |
| T017 | Full secret scan (raw/compacted/base64/wrapped) + secret slot per provider (M2) | TODO |  |
| T018 | tool-runtime: catalog LLM-facing vs host-internal (law #9) | TODO |  |
| T019 | Path jail resolve symlink + git_* family + acceptance runner | TODO |  |
| T020 | Law #3 prompt pin + #11 catalog budget + tools/prompt_pin.txt | TODO |  |
| T021 | provider-plane adapters + router + rustls transport | TODO |  |
| T022 | Law #1 OS_ALLOWED two-way half + lower PANIC_DEBT of #8 | TODO |  |
| T023 | Three pure-Rust Office tools | TODO |  |
| T024 | office_render drives soffice | TODO |  |
| T025 | Web egress group: fetch, web_search, youtube_latest (M3) | TODO |  |
| T026 | Remaining five ACP CLIs + Check sign-in (one PR per CLI) | TODO |  |
| T027 | Three non-ACP presets (one PR per preset) | TODO |  |
| T028 | Skills: three-tier loader + skills/ outside crate | TODO |  |
| T029 | Turn engine: run block, loop guard, auto-compact, checkpoint gutter, caps | TODO |  |
| T030 | TeamPlanDag waves + reviewer advisory + bounded parallel read-only worker | TODO |  |
| T031 | bench/: delegated arm + native arm + grader + one baseline + ACP wire tap (M4) | TODO |  |
| T032 | desktop/src-tauri + single-instance + dialog + laws #2 #6 | TODO |  |
| T033 | Wire real data into cloned UI + docs/desktop.md | TODO |  |
| T034 | Keyboard map + dev.sh + build-sidecar --stage --release + deb staging | TODO |  |
| T035 | browse loopback serve + EGRESS_TOOLS + never-auto-approve list (M5) | TODO |  |
| T036 | MCP: mcp/ + manifest, fingerprint per launch, PID + user namespace, stop verified | TODO |  |
| T037 | fuzz/: property targets on patch/wire/OOXML/URL/path + seed numeric spellings | TODO |  |
| T038 | Multi-writer concurrency — blocked by T031 | TODO |  |
| T039 | platform.yml two-distro matrix + tools/platform_test_counts.txt | TODO |  |
| T040 | docs/status.md exhaustive: every cap, refusal message, recovery path | TODO |  |
