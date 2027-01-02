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
| What one nod covers | the whole plan revision — one answer for every card that cites it and stays inside its unit | The unit of approval is the work unit in the DAG (§5), the plan revision is the decision, and the digest already carries `plan_id`, so two plans with the same units cannot share an answer |

A fifth reading had to be settled here rather than in the spec. `docs/how-it-runs.md` used to list "the handoff
card that supplies an allowlist per unit (T012)" as pending. A child's environment is fixed at exec
(`EnvPlan::apply`, and `Live::open` spawns one driver per session with the twelve names of
`serve::CHILD_ENV`), so a card cannot hand names to a driver that is already running. T012 therefore
**checks** a card's `env_allowlist` against the names the session's driver actually received — read back off
the spawn through `Live::env_names`, not a second copy of the list — and refuses a card that claims one it
never got (`env_not_granted`). The per-unit spawn belongs to the row that spawns per unit. Both places in
`how-it-runs.md` are corrected to say that.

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
  private `cycle()`: one walk, and the cycle arm now names the units left over (the gate's law #13 red-proof
  went from 6 plants to 7 with the reworded-plan case). T030 builds waves on it.

## The approval ledger — `runtime/src/team/`

`runtime/src/team/` is the orchestrator directory `docs/SPEC.md` §2 reserves; T013 adds its lease gate
beside this file. `team/approve.rs` owns one thing: given a plan and a card, was this handoff decided?

| `Verdict` | Reached when | Then |
|---|---|---|
| `ApprovedRevision` | the operator answered for this revision and `covers(card)` holds, with every env name granted | one turn, prompted from the plan's unit |
| `Denied` | the operator answered no | skip the card; every unit depending on it reports `Blocked` |
| `Blocked` | a unit upstream in `order()` was denied outright | never reaches the driver, and is not asked a second time |
| `VoidRevision` | the plan's revision is not the revision answered, or the plan fails `validate()` | nothing in the batch runs; ask again |
| `OutsideScope` | `covers` returns `ScopeOutsidePlan` or `UnknownUnit` | recorded and never run — a nod covers the plan, not a path the plan never named |
| `Undecided` | nothing was recorded | the card cannot run; this is the state clause 1 forbids |
| `EnvNotGranted` | the card names an env variable the session's driver never received | recorded and never run |

Order is not a second decision: `in_plan_order(plan, cards)` is the one walk the question and the dispatch
both read, so the batch an operator was shown is the batch that runs, in the order they read it.

Lifetime: a grant lives for the revision it was given against — one string, since the digest carries the
`plan_id` — and one `Ledger` lives for one `--plan` run. Editing the plan changes the digest and voids it (§5).
There is **no** `always` on this axis: a card that reaches a person or a public host is never answered by a
remembered grant, and the slash commands that would reset one (`/new`, `/resume`, `/clear`) do not run in a
plan session, because the session ends when the batch it was launched with is answered. In `--serve` mode
nobody is there to be asked, so a plan is refused at startup (`needs_a_reader`) rather than declining every
card in the file in silence — a different case from a permission request inside a turn, which `decline`
answers as a refusal and carries on.

## The REPL surface

With `--plan`, the session runs the plan instead of free chat: one question for the batch, then one turn per
approved card. Product text is Vietnamese (`AGENTS.md`), the language rule §8 of the spec points at for
user-facing strings; wire names stay English (`protocol/src/event.rs:1`).

```
plan · plan-ci-logs · 4 unit · sha256:6d1f… — sửa plan là đổi hash, phê duyệt cũ mất hiệu lực
cần phê duyệt · 3 bàn giao trên plan plan-ci-logs
  card-u2 → opencode · [write .github/workflows/ci.yml] · lease single_writer · external · jail non-enforced · egress provider-managed · cap 900s/60000t · env HOME,PATH
  card-u3 → codex · [read docs/SPEC.md] · lease read_only · external · jail non-enforced · egress provider-managed · cap 120s
  card-u4 → felinum · [read xtask/src/laws.rs] · lease read_only · native · jail enforced · egress sidecar-resolved · cap 60s
  1. duyệt cả plan  2. từng bàn giao  3. từ chối  (Enter = từ chối)
```

The stamp is the digest shortened to four hex digits and an ellipsis — long enough to compare against the file
the operator was given, short enough to read; the full value stays on the frames. A card with no ceiling arm
set shows no `cap` segment rather than a `0` one.

An answer of `2` asks card by card, in `in_plan_order`. Every card then gets one line on the stream —
`· bàn giao <card_id>: <word>` — including the refused and the blocked, before any driver is asked for
anything; a batch that cleared nothing says so (`— không bàn giao nào chạy`). Each dispatch prints the frames
the driver sends back, and the turn the card runs is built from the fields the operator was shown — the unit's
`objective` plus its declared paths — never from a card payload: the object the decision attaches to is the
frame on the wire.

A plan file that does not read back, a `--plan` handed to `--serve`, and a `--plan` argument with no value are
all refused before a child is spawned. The last is a usage error (exit `2`); the first two print `refused · …`
and exit `1`, the codes `main` allocates.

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
  error. Nothing renders the decision until `T033`, and `docs/status.md` §10 records that as a stated gap, not
  a silent one.

## Not in this row

The single-writer lease, its TTL and the per-unit ceilings (T013); the store a decision lands in and the
law #7 corpus (T014); the tool-plane `ApprovalMode` engine and the never-auto-approve kinds (T018, T029,
T035); waves, the reviewer advisory and read-only parallel workers (T030); any card view in the desktop
(T033). `runtime/src/team/approve.rs` is the seam each of those calls, so none of them needs to re-decide
what an approval means.

## Evidence

Every behaviour gets a test that reads red before it is written (L04), and every guard was then seeded with a
mutation to prove the test still catches it. Named for what they catch:

**Deriving the revision** (`protocol/src/handoff.rs`)

- `the_digest_moves_with_every_field_the_owner_reads` — an objective, a dependency, a scope path or the plan id
  changing changes the stamp.
- `a_plan_that_states_a_revision_it_cannot_prove_is_refused` — the digest rule; breaks if the digest skips a
  field, so a re-worded objective would keep an approval.
- `a_plan_reworded_under_its_own_revision_is_a_finding` — `RevisionNotDerived` fires on a plan re-stamped by
  hand after an edit.
- `the_units_run_in_dependency_order_not_declaration_order`,
  `a_chain_and_its_ties_settle_one_wave_at_a_time`, `a_cycle_names_every_unit_no_order_can_run` — the one walk
  the ledger and the terminal share.

**The decision on the wire** (`protocol/src/event.rs`)

- `the_decision_frame_names_the_card_it_gates` and `a_decision_travels_as_the_verdict_alone` — the frame carries
  the four facts and no free text; the seven verdicts each appear in a golden line, which
  `every_event_variant_and_enum_spelling_appears_in_a_golden` enforces.

**The ledger** (`runtime/src/team/approve.rs`)

- `one_nod_at_plan_level_clears_every_card_inside_it` — forty cards over one plan, one reader question, forty
  dispatches, and the batch is run in plan order with the file having listed them newest-first. The row's
  clause 2.
- `a_card_reaches_no_driver_without_a_recorded_decision` — clause 1.
- `a_denied_unit_blocks_everything_behind_it` — DAG order, not declaration order, through a blocked unit.
- `a_unit_the_batch_carries_no_card_for_is_nobody_s_refusal` — a unit nobody was offered is not a refusal.
- `a_wider_card_asks_again_and_a_narrower_one_does_not` — `covers` in both directions.
- `an_edit_to_the_plan_voids_the_approval_it_was_built_on` — a re-stamped plan, and a widened one that kept the
  old stamp.
- `a_plan_that_does_not_validate_under_its_own_stamp_approves_nothing` — a provable digest over a graph that
  cannot run.
- `a_card_naming_an_ungranted_environment_variable_is_refused` — the §5 reading above.
- `an_answer_can_be_changed_but_never_forgotten`, `a_refused_card_stays_refused_after_a_second_nod` — a second
  nod does not turn a no into a yes.

**Reading a plan file** (`runtime/src/team/plan.rs`)

- `a_handoff_file_reads_back_as_the_plan_and_cards_it_states`,
  `a_blank_line_between_frames_is_not_a_frame` — the frames come back unchanged, and hand-edited whitespace is
  not a frame.
- `a_frame_the_wire_refuses_names_the_line_it_failed_on`,
  `a_card_that_does_not_validate_is_refused_by_the_line_it_sits_on` — a refusal names `file:line`.
- `a_plan_that_cannot_prove_its_own_revision_is_refused_before_the_question` — the question is never asked about
  a plan that cannot prove its stamp.
- `a_file_with_no_plan_or_no_card_or_two_plans_says_which_is_missing` — three different silences, three
  different sentences.

**The terminal surface** (`runtime/src/repl.rs`)

- `the_plan_question_shows_every_card_once_and_says_what_the_numbers_mean` — one row per card, the numbers
  spelled out, the stamp shown short and never whole.
- `a_card_line_names_the_claim_and_the_ceiling_the_way_the_wire_spells_them` — the words on screen are the words
  on the frame (`lease single_writer` against `"mode":"single_writer"`), and an unset arm is absent rather than
  zero.
- `a_batch_answer_is_asked_once_and_the_reader_that_ends_refuses` — end-of-input is a refusal, and the question
  is on the terminal before the reader is reached, as `the_question_is_on_the_terminal_before_an_answer_is_read`
  already proves for permissions.
- `a_per_card_answer_runs_only_the_cards_it_said_yes_to` — a card said no, its unit is `blocked`, and the cards
  were asked in plan order.
- `a_turn_is_built_from_the_plan_and_never_from_the_card_that_asks_for_it` — a card that names another driver or
  wider paths runs neither.
- `a_card_that_reaches_past_its_unit_is_recorded_and_never_runs`.

**The sidecar** (`runtime/src/bin/felinum_sidecar.rs`)

- `a_plan_handed_to_a_served_stream_is_refused_instead_of_declining_every_card` — `--plan` with `--serve` is a
  startup refusal; a terminal session with a plan is not.
- `a_plan_that_cannot_be_read_is_refused_by_the_path_it_was_given` — a missing file and an empty one are refused
  by name, and `an_option_this_build_does_not_know_stops_before_a_driver_starts` covers `--plan` with no value
  and given twice.

**Seeded mutations.** Against the committed tree, eleven plants on the ledger (each verdict clause, the
ask-once rule, the carried-unit rule, the plan-order walk) and twenty-one on the surface (the two answer keys,
the per-card yes, which question the per-card path prints, the order it prints them in, the decision record,
the turn's source of truth, the refusal words, the blank-line skip, `card.validate`, `plan.validate`, the
empty-batch and second-plan refusals, the `--serve` pairing, the usage messages, the help text). Each plant
named the test that had to go red; twenty of twenty-one bit on the first run and the one that stayed green —
the header's shortened stamp — was a missing assertion rather than a dead guard, so the test now pins the
four-digit form and the absence of the whole digest, and that plant bites too.

Gate: `cargo run -p xtask -- verify`, green before push, CI on the same command (L06). Measured on this
committed tree: `GATE: PASS (31 pass, 0 skip)`, 300 tests, 7 red cases in
`law-13-handoff-is-wire-data-red-proof` (the reworded-plan-under-its-own-revision plant is the seventh),
4 handoff frames in `fixtures/protocol/handoff.ndjson`. Baseline when the branch opened was 267 tests and 6 red
cases — `docs/status.md` §8 carries the rest of the current numbers.

Rollback (L19): revert the branch's commits. Undo removes `docs/tasks/T012-handoff-approval.md`,
`protocol/src/sha256.rs`, `protocol/src/handoff.rs::digest/order`, `Event::HandoffDecision`,
`runtime/src/team/` (`approve.rs`, `plan.rs` and the module doc), `runtime/src/fixtures.rs`, `--plan` and
`needs_a_reader`/`load_plan` in `runtime/src/bin/felinum_sidecar.rs`, the `granted` field and the `env_names`
accessor in `runtime/src/serve.rs`, the approval lines in `runtime/src/repl.rs`, the golden line in
`fixtures/protocol/edge-cases.ndjson` and `protocol/src/golden.rs`, the regenerated
`desktop/src/protocol.ts`, and restores `xtask/src/sha256.rs` plus the old `revision` cell in
`fixtures/protocol/handoff.ndjson`. No data is migrated and nothing external is touched.

