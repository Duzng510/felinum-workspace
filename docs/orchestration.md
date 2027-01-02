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
| `env_allowlist` | which variables the child receives | the supervisor resolves names into values |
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
in the UI), the path jail behind `scope`, the environment scrub behind `env_allowlist`, and the turn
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
