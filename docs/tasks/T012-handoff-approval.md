# T012 — the handoff card on the REPL, approved once at plan level

`docs/SPEC.md` §5 fixes what a handoff must say out loud and §6 line **T012** fixes what this row has to
make true: **no handoff runs without a decision**, and **40 calls are not 40 nods**. The wire types
(`protocol::handoff`) landed at T005 and the gate that reads them at T007; T011 gave the sidecar a REPL and
one live driver. What is missing is the moment a person says yes, and the thing that remembers it.

## Decisions taken by the owner (2027-01-02)

| Question | Chosen | Why it beats the alternative |
|---|---|---|
| Who derives a plan's `revision` | `protocol` — `sha256` moves down from `xtask`, `TeamPlanDag::digest()` is the only producer | A caller-supplied revision is a string that survives an edit to the units, which is the exact failure §5 says voiding is supposed to catch. `desktop/src-tauri` depends on `protocol` alone (§2), so the rule has to live there for the host to check a plan it displays |
| Where a decision is recorded | a new `Event` variant on the stream | T014's record and T033's UI both read the stream; a decision that only prints to a terminal is prose, and §5 forbids a handoff that exists only as prose |
| How a plan reaches the REPL | `--plan <ndjson>` at launch, decoded through `HandoffObject::decode` | Tests real args and exit codes (CLI profile, `HOUSE_RULES.md` §5) without opening a slash-command namespace: today every line that is not `/quit`/`/exit`/`:q` is a prompt, and `repl.rs:672` pins that |
| What one nod covers | the whole `(plan_id, revision)` | The unit of approval is the work unit in the DAG (§5), the plan revision is the decision, so one answer clears every card that cites it and stays inside its unit |

A fifth reading had to be settled here rather than in the spec. `docs/how-it-runs.md:168` lists "the handoff
card that supplies an allowlist per unit (T012)" as pending. A child's environment is fixed at exec
(`EnvPlan::apply`, and `Live::open` spawns one driver per session with the twelve names of
`runtime/src/serve.rs:27`), so a card cannot hand names to a driver that is already running. T012 therefore
**checks** a card's `env_allowlist` against the names the session's driver actually received and refuses a
card that claims one it never got; the per-unit spawn belongs to the row that spawns per unit (T030). The
"not yet" line in `how-it-runs.md` is corrected to say that.

## Deriving the revision

- `protocol/src/sha256.rs` holds the implementation already committed at `xtask/src/sha256.rs` (FIPS 180-4,
  written by hand so the palette pin needs no new dependency), with its known-answer tests moved with it.
  `xtask/src/palette.rs:9` and `xtask/src/main.rs:13` re-point at `protocol`; the file in `xtask` is deleted.
  One source per fact (L08), and `protocol` stays a leaf: std only, so the `protocol-leaf` check is
  unaffected and no dependency enters `Cargo.lock`.
- `TeamPlanDag::digest()` returns `sha256:<64 hex>` over the plan's own serialized bytes with `revision`
  removed: the same `serde_json` (`preserve_order`) and the same declaration order that frames the wire, so
  the digest is the bytes a reviewer was shown, not a re-serialization of them. `plan_id` is inside the
  digest, so two plans with identical units under different ids do not share a revision.
- `TeamPlanDag::validate()` refuses a plan whose `revision` is not its own `digest()`. Putting the rule in
  `validate()` rather than only in the approval path is deliberate: law #13 already runs every committed
  frame under `fixtures/protocol/` through `protocol` itself, so the forgery check is enforced by the gate
  with no new law and no new code in `xtask` beyond the planted red case.
- Consequences, all in the same commit: `fixtures/protocol/handoff.ndjson` line 1 now carries a revision it
  can prove (it was the hand-written token `8f3a91c2`) and the three cards cite it; the `PLAN`/`CARD` probe
  constants in `xtask/src/handoff.rs` became `plan(revision)` / `card(plan_revision)` builders around one
  `REV` constant, pinned against the type by `the_probe_plan_states_the_revision_it_proves`, so a clean probe
  stays clean for the right reason; the fixtures in `protocol/src/handoff.rs` tests stamp themselves in
  `sample_plan()`. `HandoffError` gains `RevisionNotDerived { stated, digest }`, one arm naming the fix to
  make, in keeping with "every arm points at a field the owner has to fix".
- `TeamPlanDag::order()` returns the units in dependency order, ties broken by `unit_id`. It replaces the
  private `cycle()`: one walk, and the cycle arm now names the units left over (`AGENTS.md` law #13's red
  cases went from 6 to 7 with the reworded-plan plant). T030 builds waves on it.

## The approval ledger — `runtime/src/team/`

`runtime/src/team/` is the orchestrator directory `docs/SPEC.md` §2 reserves; T013 adds its lease gate
beside this file. `team/approve.rs` owns one thing: given a plan and a card, was this handoff decided?

| `Verdict` | Reached when | Then |
|---|---|---|
| `ApprovedRevision` | the operator approved `(plan_id, revision)` and `covers(card)` holds | dispatch, no question |
| `Denied` | the operator answered no | skip the card; every unit depending on it reports `Blocked` |
| `Blocked` | a unit upstream in `order()` was denied | never reaches the driver |
| `VoidRevision` | the plan's revision is not the revision approved, or the plan fails `validate()` | refuse the whole plan, ask again |
| `OutsideScope` | `covers` returns `ScopeOutsidePlan` or `UnknownUnit` | ask for that card alone — a narrower card is normal, a wider one re-plans |
| `Undecided` | nothing was recorded | the card cannot run; this is the state clause 1 forbids |
| `EnvNotGranted` | the card names an env variable the session's driver never received | refuse the card, name the variable |

Lifetime: a grant lives for the session, keyed by `(plan_id, revision)`. Editing the plan changes the digest
and voids it (§5). `/new`, `/resume`, `/clear` and a workspace change clear it — same rule §5 already states
for the tool-plane `always` flag, and there is **no** `always` on this axis: a card that reaches a person or
a public host is never answered by a remembered grant. In `--serve` mode nobody is there to be asked, so a
card needing a decision is refused exactly as `felinum_sidecar.rs:191` declines a permission request, and
`--plan` with no interactive reader is refused at startup instead of silently declining forty handoffs.

## The REPL surface

With `--plan`, the session runs the plan instead of free chat: one question for the batch, then one turn per
approved card. Product text is Vietnamese (`AGENTS.md`), the language rule §8 of the spec points at for
user-facing strings; wire names stay English (`protocol/src/event.rs:1`).

```
plan · plan-ci-logs · 4 unit · sha256:6d1f… — sửa plan là đổi hash, phê duyệt cũ mất hiệu lực
cần phê duyệt · 3 bàn giao trên plan plan-ci-logs
  card-u2 → opencode [write .github/workflows/ci.yml] · lease single_writer · cap 900s/60000t
  card-u3 → codex [read 2] · lease read_only · jail non-enforced · egress provider-managed
  card-u4 → felinum [read xtask/src/laws.rs] · native · enforced
  1. duyệt cả plan  2. từng bàn giao  3. từ chối  (Enter = từ chối)
```

An answer of `2` asks per card, in `order()`. Each dispatch prints the frames the driver sends back, and the
turn the card runs is built from the fields the operator was shown — the unit's `objective` plus its declared
paths — never from a card payload: the object the decision attaches to is the frame on the wire. A driver
that was refused at handshake, a plan file that does not read back, and a `--plan` argument with no value
are all refused before a child is spawned; the last one is a usage error (exit 2), the first two print
`refused · …` and exit 1, matching `felinum_sidecar.rs:85`.

## On the wire

`Event::HandoffDecision { turn_id, card_id, unit_id, plan_revision, verdict }`, `turn_id` null before the
turn it gates. `verdict` is the snake_case spelling of the table above, and it carries the whole reason: no
free-text field, so the strings a reviewer needs stay in one place. Consequences:

- `protocol/src/golden.rs` is generator output, and
  `protocol/tests/golden_bytes.rs::every_event_variant_and_enum_spelling_appears_in_a_golden` refuses a
  variant with no golden line — so the new frame is added to the edge stream through the reviewed action
  `FELINUM_ACCEPT_GOLDENS=1 cargo test -p protocol --test golden_bytes`, and the diff is the wire decision.
- `desktop/src/protocol.ts` regenerates with `cargo run -p xtask -- ts-types --write`; `wire-mirror --check`
  is what the gate runs.
- `desktop/src/adapter/fold.ts` has no `default:` arm, so an unhandled event is dropped without a compile
  error. Nothing renders the decision until T033, and `docs/status.md` §9 records that as a stated gap, not
  a silent one.

## Not in this row

The single-writer lease, its TTL and the per-unit ceilings (T013); the store a decision lands in and the
law #7 corpus (T014); the tool-plane `ApprovalMode` engine and the never-auto-approve kinds (T018, T029,
T035); waves, the reviewer advisory and read-only parallel workers (T030); any card view in the desktop
(T033). `runtime/src/team/approve.rs` is the seam each of those calls, so none of them needs to re-decide
what an approval means.

## Evidence

Every behaviour gets a test that reads red before it is written (L04). Named for what they catch:

- `a_plan_that_states_a_revision_it_cannot_prove_is_refused` — digest rule; breaks if the digest skips a
  field, so a re-worded objective would keep an approval.
- `one_nod_at_plan_level_clears_every_card_inside_it` — forty cards built over one plan, one reader
  question, forty dispatches; the row's clause 2.
- `a_card_reaches_no_driver_without_a_recorded_decision` — the ledger refuses, the scripted child's stdin
  stays empty; clause 1.
- `a_denied_unit_blocks_everything_behind_it` — DAG order, not declaration order.
- `a_wider_card_asks_again_and_a_narrower_one_does_not` — `covers` in both directions.
- `an_edit_to_the_plan_voids_the_approval_it_was_built_on` — revision change after a grant.
- `a_card_naming_an_ungranted_environment_variable_is_refused` — the §5 reading above.
- `a_batch_answer_is_asked_once_and_the_reader_that_ends_refuses` — end-of-input is a refusal, and the
  question is on the terminal before the reader is reached, as `repl.rs:797` already proves for permissions.
- `law-13-handoff-is-wire-data-red-proof` gains the forged-revision plant; the count in `AGENTS.md` moves.

Gate: `cargo run -p xtask -- verify`, green before push, CI on the same command (L06). Baseline at branch
open: `GATE: PASS (31 pass, 0 skip)`, 267 tests, 4 handoff frames in the committed fixture. Re-measure at
commit time — a number copied from an earlier run describes the tree it was taken on.

Rollback (L19): revert the branch's commits. Undo removes `docs/tasks/T012-handoff-approval.md`,
`protocol/src/sha256.rs`, `protocol/src/handoff.rs::digest/order`, `Event::HandoffDecision`,
`runtime/src/team/`, `--plan` in `runtime/src/bin/felinum_sidecar.rs`, the golden line in
`fixtures/protocol/edge-cases.ndjson` and `protocol/src/golden.rs`, the regenerated
`desktop/src/protocol.ts`, and restores `xtask/src/sha256.rs` plus the old `revision` cell in
`fixtures/protocol/handoff.ndjson`. No data is migrated and nothing external is touched.
