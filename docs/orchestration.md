# Orchestration

The unit of work in this product is a **handoff**: one work unit, given to one target, under one
approved plan revision. This file describes the shape of that object and where each part of it gets
enforced. The types live in `protocol::handoff`; the spec that fixed them lives in `docs/SPEC.md`.

## One handoff, one object

A handoff is a serialized object on the wire, not a paragraph in a prompt. `HandoffObject` carries
either a `HandoffCard` or the `TeamPlanDag` it belongs to, framed by the same NDJSON `Frame` as the
event stream: one newline-terminated JSON object per handoff, `v` first so a reader refuses a schema
it does not speak before it touches the payload.

Nothing a reviewer needs may be recovered from prose. `HandoffCard::validate` refuses a card that
leaves one of these unstated, and every rejection names the field to fix:

| Field | Question it answers | Who acts on it |
|---|---|---|
| `backend` | which CLI runs this work unit | the supervisor spawns it, the adapter talks to it |
| `scope.write` | which files this unit may change | the path jail, the diff queue |
| `scope.read` | what the plan was built on | a reviewer sees the context instead of guessing it |
| `lease` | which paths are claimed, and as what | the single-writer lease gate in `runtime/src/team/` |
| `env_allowlist` | which variables this card expected the child to carry | the approval ledger, which checks the names against the ones the child was actually spawned with — a card is never a grant |
| `cap` | when the unit must stop | the turn engine arms the ceiling and halts at it |
| `lane`, `jail`, `egress` | how far this side's guarantees reach | the UI, the session record, the reviewer |
| `plan_revision` | which decision approved this | the plan, not the card |

`ApprovalMode` is a second, separate axis and does not appear on a card. It answers whether a tool
call *inside* a running turn needs an answer (`ask` / `auto` / `full`, native lane only). A handoff
is approved at work-unit level, by the plan revision, and no approval level answers a card that
reaches a person or a public host. Kinds that never auto-approve belong to the approval engine that
enforces them, not to the wire type.

## Lane flags are stated, not inferred

An external lane is a different vendor's CLI doing the real work. This sidecar cannot jail its
filesystem writes or resolve its DNS, so the card itself carries `jail: non-enforced` and
`egress: provider-managed`. That is not a degraded mode to be hidden: a native card carries
`jail: enforced` and `egress: sidecar-resolved`, and a card whose flags disagree with its lane is
refused. A consumer that only reads the flags still learns what is not being enforced.

## The revision is derived, never typed

`TeamPlanDag::revision` is not a field an author fills in. `digest()` hashes the plan's own bytes — its
`plan_id` and every unit with its objective, dependencies and scope — and `validate` refuses a plan whose
stated stamp is not that digest, naming the one to write instead (`revision_not_derived`). So a plan that
was edited under an approval cannot present the approval as still current: the identity a nod attaches to is
a fact about the plan's content, and one sha256 in one place (`protocol::sha256`) is what computes it.

The stamp is deliberately the whole plan rather than one unit: a unit's scope and premises are its
dependencies, so an edit anywhere can change what a nod downstream meant.

## Scope and coverage

Scope paths are workspace-relative. A card that names an absolute path, a home path or a `..` segment
is refused before the question of the jail is ever reached — the claim itself must not describe an
escape.

`TeamPlanDag::covers(card)` is the approval rule:

- the card must cite a unit the plan declares;
- the card's `plan_revision` must equal the plan's `revision`;
- every path on the card must sit inside that unit's scope.

A narrower card than its unit is the normal case: approval covers a ceiling, and running less of it
needs no new decision. A card that reaches past its unit is not quietly widened — the unit is
re-planned under a new revision hash and the owner is asked again. That is also what makes a batch
approval at plan level meaningful: editing the plan changes the revision and voids every card citing
the old one.

The plan's own shape is checked too: unique unit ids, dependencies that name declared units, and no
cycle. A cycle is reported as the set of units that can never be ordered, which includes anything
waiting behind it.

## Who answers, and what the answer covers

`runtime/src/team/approve.rs` holds the one record of what a person said, and it is the only place a
plan-level approval is interpreted — a card view, a wave runner and a lease gate that each re-decided what a
nod meant would drift apart in the one place where drifting is a security hole. A grant attaches to a
revision, not to a card and not to a session, so the answer retires exactly when the plan's bytes change.

Every card in a batch comes back as one of seven verdicts, and each one is a different thing to do:

| Verdict | When | What follows |
|---|---|---|
| `approved_revision` | answered yes, inside its unit's scope, asking only names the child carries | one turn, prompted from the plan's unit |
| `denied` | the operator said no | nothing runs for that card |
| `blocked` | a unit it waits behind was denied outright | not asked a second time |
| `void_revision` | the plan no longer proves the stamp the answer was given against, or does not validate | nothing in the batch runs |
| `outside_scope` | the card reaches a path its unit never declared | no run, and the nod is not read as covering it |
| `undecided` | no answer was recorded | never reaches a driver |
| `env_not_granted` | the card names a variable the child was not spawned with | no run |

The answer is itself wire data, not a line of terminal text: `Event::HandoffDecision` carries the card, the
unit, the revision and the verdict, and the record is written for every card in the batch before a driver is
asked for anything — including the ones that ran nothing, since a decision nobody recorded is indistinguishable
from a card nobody was shown.

A plan reaches that record from a terminal with a person in front of it (`felinum-sidecar --plan <file>`), and
only from one: a served stream has nobody to ask, so `--plan` with `--serve` is refused at startup rather than
declining every card in the file without saying so.

What an answer does *not* yet buy is the rest of the pipeline: acquiring the lease a card claims, halting a
turn at the ceiling it states, or running a batch as waves. Those are `T013` and `T030`, and the ledger
is deliberately silent about them so neither row can claim an approval it was never given.

## The lease

A lease names the paths a unit claims and the mode it claims them in — `single_writer` or
`read_only`. Its holder is the card's `unit_id`; a lease is a claim on paths, not on a person.

Three rules are declared here and enforced elsewhere:

- a unit with write scope must hold a `single_writer` lease over those paths; a write that runs
  without one is a refusal, not a warning;
- a `read_only` lease cannot carry write scope, which is what lets read-only and review units share
  a path while a writer holds one;
- a lease cannot claim a path the card did not declare in its scope.

Protocol deliberately holds **no** lease lifetime. TTL, the release path, and what happens to a claim
when the sidecar dies mid-unit are undecided, and the row that builds the lease gate has to settle
them in its plan doc, with a crash-recovery case, before it codes a mechanism. A number invented here
would become a policy nobody measured.

## Ceilings

`CostCap` has three arms — `seconds`, `tokens`, `credits` — and every one is optional. An unset arm
means this card caps nothing; a card with all three unset is refused, because running uncapped is the
failure the ceiling exists to prevent. No default lives in this crate: a ceiling is a number the owner
set or a baseline measured, and the reference values the spec quotes are not yet measured on this repo.

## What is not decided by these types

Enforcement, and it is not advisory: the single-writer lease gate in `runtime/src/team/` (not a badge
in the UI), the path jail behind `scope`, the granted-name check behind `env_allowlist` — the scrub itself
belongs to the spawn, which reads a driver's own list rather than a card — and the turn
engine that arms `cap`. `protocol` only fixes what a handoff must say out loud, so that the first
spawn attempt, the session record and the reviewer are all reading the same declared object.

## The gate reads the same type

A card committed to this repo is checked by the code that is supposed to honour it. The gate decodes
every frame under `fixtures/protocol` through `HandoffObject::decode`, then calls the same
`HandoffCard::validate`, `TeamPlanDag::validate` and `covers` a runtime would call, so a committed card
that no longer reads back, or one that reaches past its plan, reddens the gate rather than the first
spawn. A rule the gate re-implemented in its own words could go green while the type moved, which is the
same failure as a handoff written as prose.

The second half is the inverse: a card payload that turns up inside the text of a skill pack or an MCP
manifest is a finding, because nothing on that path validates it. `cargo run -p xtask -- laws` prints
both halves, and each one carries a planted error that proves it can still go red.
