# Status: the contract file

This is the single place the product states what it enforces: every ceiling, every refusal message,
every recovery path, every command that rewrites a pinned file. It opens with the session record and
closes when it covers shipped behaviour, and a PR that changes one of these strings changes this file
in the same commit.

Not a changelog, not a design doc, not a task list: `docs/SPEC.md` carries intent,
`docs/orchestration.md` carries the handoff rules, `docs/TASKS.md` carries row state. Everything below
is greppable — a number, a literal token, or a message a reader can match against real output.
Measurements carry the date they were taken; an undated number is a claim, not a measurement.

## 1. Session record and the store it lands in

`protocol::SessionRecord` (`protocol/src/record.rs`) is declared before any backend exists, because
`memory`, `session_search`, `/recall` and the sidebar history all read the same row. A field only one
side knows about is discovered after the database is already on disk, which is why the shape lives in
the leaf crate and not in a `CREATE TABLE`. The store — SQLite + FTS in XDG state — is built with the
first real backend run; this section is the schema it is built to.

### The frame

One record is one NDJSON frame, framed exactly like an event (`protocol/src/ndjson.rs`), with `v`
first and deliberately **no `"type"` tag**: serde's internal tagging is an enum feature, so a tag on a
struct would be bytes promising a discriminator nothing reads. Field order is declaration order.

```json
{"v":1,"record_id":"r-1","session_id":"s-9","turn_id":"t-1","unit_id":"u-1","backend":"acp:opencode","lane":"external","jail":"non-enforced","egress":"provider-managed","lease":{"mode":"single_writer","paths":["protocol/src/record.rs"]},"outcome":"completed","timing":{"seconds":12,"tokens":3400,"credits":null},"body":"Đã vá schema, đang chạy gate."}
```

### What each column answers

| Question a later reader asks | Record field | Store column |
|---|---|---|
| which work-unit ran | `unit_id` (`null` = solo turn) | `record.unit_id` |
| which claim it held | `lease.mode`, `lease.paths` | `record.lease_mode`, `record.lease_paths` |
| what it cost | `timing.seconds` / `.tokens` / `.credits` | `record.seconds` / `tokens` / `credits` |
| what it said | `body` | `record.body`, indexed by `record_fts` |
| which stream it belongs to | `session_id`, `turn_id` | `record.session_id`, `record.turn_id` |
| who ran it and how confined | `backend`, `lane`, `jail`, `egress` | same names |
| how it ended | `outcome` | `record.outcome` |
| which row this is | `record_id` | `record.record_id` (unique) |

**Null rule.** An absent value and a measured zero are different facts and never share a spelling.
`timing.tokens = 0` means the backend reported zero; `NULL` means it reported nothing. A whole
all-`NULL` timing is a turn that said nothing about cost, which is the normal shape of a cancelled run.
`unit_id IS NULL` means no plan node stood behind the turn — not a turn whose plan was forgotten. The
same rule holds in the UI mirror: `timingLine` in `desktop/src/adapter/fold.ts` renders an unmeasured
turn as an empty string rather than a row of zeroes.

### Home

`$XDG_STATE_HOME/felinum/sessions.db`, falling back to `~/.local/state/felinum/sessions.db` when the
variable is unset. Not a temp directory, not inside the workspace, not next to the binary: the store
outlives a checkout and a build, and it holds the text of every turn taken on this machine. It is a
user file, so it never appears in a gate fixture and never travels in a commit.

### Schema

```sql
CREATE TABLE session (
  session_id  TEXT PRIMARY KEY,
  workspace   TEXT NOT NULL,
  backend     TEXT NOT NULL,
  opened_at   INTEGER NOT NULL           -- unix seconds, sidecar clock
);

CREATE TABLE record (
  rowid        INTEGER PRIMARY KEY,
  record_id    TEXT NOT NULL UNIQUE,     -- replay of the same block is an update, not a second row
  session_id   TEXT NOT NULL REFERENCES session(session_id),
  turn_id      TEXT NOT NULL,
  unit_id      TEXT,                     -- NULL: solo turn
  backend      TEXT NOT NULL,            -- spelled as the stream opened it, e.g. acp:opencode
  lane         TEXT NOT NULL,            -- native | external
  jail         TEXT NOT NULL,            -- enforced | non-enforced
  egress       TEXT NOT NULL,            -- sidecar-resolved | provider-managed
  lease_mode   TEXT,                     -- NULL with no claim: single_writer | read_only
  lease_paths  TEXT,                     -- JSON array of workspace-relative paths
  outcome      TEXT NOT NULL,            -- completed | cancelled | failed
  seconds      INTEGER,
  tokens       INTEGER,
  credits      INTEGER,
  body         TEXT NOT NULL,            -- empty means the turn said nothing, not that it refused
  created_at   INTEGER NOT NULL          -- unix seconds, stamped by the writer, not a wire field
);

CREATE INDEX record_unit  ON record(unit_id);
CREATE INDEX record_turn  ON record(session_id, turn_id);
CREATE INDEX record_time  ON record(created_at);

CREATE VIRTUAL TABLE record_fts USING fts5(
  body,
  content='record',
  content_rowid='rowid',
  tokenize='unicode61'
);

CREATE TRIGGER record_ai AFTER INSERT ON record BEGIN
  INSERT INTO record_fts(rowid, body) VALUES (new.rowid, new.body);
END;
CREATE TRIGGER record_ad AFTER DELETE ON record BEGIN
  INSERT INTO record_fts(record_fts, rowid, body) VALUES ('delete', old.rowid, old.body);
END;
CREATE TRIGGER record_au AFTER UPDATE ON record BEGIN
  INSERT INTO record_fts(record_fts, rowid, body) VALUES ('delete', old.rowid, old.body);
  INSERT INTO record_fts(rowid, body) VALUES (new.rowid, new.body);
END;
```

Two boundaries the DDL states rather than assumes:

- `created_at` is store-only. `protocol` declares no clock, so a wire field carrying a timestamp would
  be a second source of ordering truth, owned by whoever serialized the frame. The writer stamps
  arrival; history sorts on that column, not on `record_id`.
- `unit_id` is a bare id. Which handoff card granted the claim is a join through the plan, and a copy
  of that answer here would be free to drift from the card that produced it.

`tokenize='unicode61'` splits on separators and keeps diacritics, which is what Vietnamese bodies need
to stay searchable as written. Accent-insensitive recall and synonym ranking are **not** decided here;
they are store-row questions with a measured query in front of them.

**Retention: undecided — pending owner.** No row count, age or byte budget is stated until the owner
sets one, and the store ships with every row kept until then. Nothing may silently prune a turn.

## 2. Reference numbers

A law reading a number that was never measured on this repo prints `SKIP (chưa đo)`, never `PASS`. The
numbers and their flags live here, not in a code comment.

| Number | Applies to | State |
|---|---|---|
| `1.88` | `rust-version` floor, law #10 | **measured 2027-01-02**: declared on both members on disk (`protocol`, `xtask`); edition 2024 puts a hard `1.85` under it, so a floor below `1.85` cannot be honest |
| `520` bytes | law #11, per-entry ceiling in `TOOLS_JSON` | `SKIP (chưa đo)` — reference from another build, never measured against this catalog; headroom unmeasured |
| `85` % of window | auto-compact trigger | `SKIP (chưa đo)` — reference from another build, no row of its own yet |
| `130` s | fuzz wall budget | `SKIP (chưa đo)` — never run on a real workload |
| platform adapter test counts | per-OS spawn tests | `SKIP (chưa đo)` |
| `250` lines | house-rules file ceiling | not enforced by any gate row; `docs/HOUSE_RULES.md` pins the edition, the check is human review |
| `0` rows | `PANIC_DEBT` — tolerated `.unwrap()` outside `#[cfg(test)]` | measured 2027-01-02: the table is empty, so any new unwrap in a scanned tree is a finding |
| `60` tokens | `tools/theme_pin.txt`, law #12 | measured 2027-01-02 |

## 3. Wire caps

| Cap | Value | Where it bites |
|---|---|---|
| schema version spoken | `v = 1` (`SCHEMA_VERSION`) | a reader refuses any other `v` before it looks at the payload |
| one object per frame | `\n`-terminated, UTF-8, no other whitespace protocol | `encode_frame` / `Decoder::push` |
| version position | first key of the frame | `Frame` declares `v` before the flattened event |
| frame wrapper | shared by events, cards and records | nothing that travels as a frame gets to pick its own framing |
| handoff surfaces | `protocol::HandoffObject` only | law #13 refuses a card that exists as prompt text |
| child environment | names only, never values | `HandoffError::EnvNameNotAVariable` |
| cost ceiling | a card sets at least one arm | `HandoffError::NoCostCeiling` |

## 4. Refusal messages

The literal strings, so a red run can be matched against them instead of paraphrased. `protocol` owns
the text: a caller that reworded it would split one law across two places.

Wire framing (`protocol/src/ndjson.rs`):

| Arm | Message |
|---|---|
| `EncodeError` | `frame did not serialize: <inner>` |
| `DecodeError::NotUtf8` | `line <n> is not valid utf-8` |
| `DecodeError::Malformed` | `line <n> is not one json object: <message>` |
| `DecodeError::UnsupportedSchema` | `line <n> declares schema <found>, this build speaks 1` |
| `DecodeError::UnterminatedLine` | `stream ended with <n> byte(s) after the last newline: a frame was cut in half` |

Session record (`protocol/src/record.rs`). The identity fields are the record's own law; everything
about trust is borrowed from the handoff rules, so a record can never be laxer than the card that
produced it.

| Arm | Message |
|---|---|
| `RecordError::EmptyField` | `` `<field>` is empty: a record states what ran, it does not leave it out`` |
| `RecordError::Trust` | the `HandoffError` text, unchanged |

Fields the record refuses when empty: `record_id`, `session_id`, `turn_id`, `backend`, and `unit_id`
when it is present but blank.

Handoff (`protocol/src/handoff.rs`) — the rules `docs/orchestration.md` explains, in the words the
code prints:

| Arm | Message |
|---|---|
| `EmptyField` | `` `<field>` is empty: a handoff states it, not a prompt`` |
| `EmptyPlan` | `the plan declares no work unit` |
| `EmptyScope` | `the scope names neither a write path nor a read path` |
| `EmptyLease` | `a single-writer lease claims no path` |
| `AbsolutePath` | `` `<path>` is absolute: scope stays workspace-relative`` |
| `ParentTraversal` | `` `<path>` steps out of the workspace with a parent segment`` |
| `WriteWithoutLease` | `a read-only lease cannot cover write path(s) <a, b>: a write needs a single-writer lease` |
| `LeaseOutsideWriteScope` | `the lease claims path(s) <a, b> that the write scope does not list` |
| `LeaseOutsideReadScope` | `the lease claims path(s) <a, b> that the read scope does not list` |
| `EnvNameNotAVariable` | `` `<entry>` is not an environment variable name: the allowlist carries names only`` |
| `NoCostCeiling` | `no ceiling is set: a card states at least one of seconds, tokens or credits` |
| `JailFlagMismatch` | ``the <lane> lane carries jail `<found>`, expected `<expected>` `` |
| `EgressFlagMismatch` | ``the <lane> lane carries egress `<found>`, expected `<expected>` `` |
| `DuplicateUnit` | ``unit `<id>` is declared twice in one plan`` |
| `UnknownDependency` | ``unit `<id>` depends on `<dep>`, which this plan does not declare`` |
| `DependencyCycle` | `units <a, b> depend on each other in a cycle: no order runs them` |
| `UnknownUnit` | ``card cites unit `<id>`, which this plan does not declare`` |
| `RevisionMismatch` | ``unit `<id>` is approved under <card_rev> but the plan is <plan_rev>`` |
| `ScopeOutsidePlan` | ``unit `<id>` reaches path(s) <a, b> outside the approved revision: re-plan and ask again`` |

Approval (`protocol::ApprovalMode`): the three wire spellings are `ask`, `auto`, `full`. Anything else
is refused at deserialize time rather than defaulted, so a typo in a setting cannot silently widen
what answers itself.

Gate verdicts (`xtask`) are literal contracts, printed exactly:

```
GATE: PASS (<a> pass, <s> skip)                                    exit 0
GATE: FAIL (<N> check(s) failed, <a> pass, <s> skip)               exit 1
GATE: SKIP (pre-init)                                              exit 2
```

with per-check states `PASS`, `FAIL`, `SKIP (<Tnnn> chưa DONE)`, `SKIP (pre-init)`, `SKIP (chưa đo)`.
No exit code other than `0`, `1`, `2` is allocated.

## 5. Egress: the choice, recorded once

SPEC leaves two shapes on the table for a name that resolves to both public and private addresses —
block the name outright, or dial only an answer that passed policy. **Chosen: dial only an answer that
passed policy.** One lookup, every answer checked, socket opened to the checked address; a name is
never the thing the policy judges, because a name can answer differently on the next lookup. Blocking
by name stays available on top of that (a deny list of hostnames is a policy input, not the invariant),
but the invariant is the address.

Consequences that stand with it: an owner-pinned address dials directly and prints as pinned; free-text
`localhost` still resolves and still prints the address it resolved to; TLS SNI and the `Host` header
keep the original hostname; loopback earns no exemption from resolve-once. Enforced by the egress
tests when the dial path exists, declared here before it does.

## 6. Recovery paths

| Failure | What happens |
|---|---|
| a frame is cut in half at the end of a stream | the decoder reports `UnterminatedLine` and the transport closes — no partial event is reconstructed from the bytes that arrived |
| a frame is not one JSON object | the line is already consumed, so the stream ends instead of continuing out of sync with the writer |
| a frame declares a schema this build does not speak | refused before payload decoding, naming the version it found |
| a stream closes with no `turn_finished` | the close renders as the end of the turn, with the outcome it carries and no cost line — a backend that died before finishing is stated, not hidden |
| a record fails `validate` | the row is not written; the turn stays visible in the session. A store that refused a row silently is indistinguishable from a turn that never ran |
| a `tool_result` arrives for a call the UI never saw | rendered as a `warn` log line naming the tool, not attached to a step that did not ask for it |
| a record is replayed | `record_id UNIQUE` makes it one row, so a retried write cannot double-count cost |
| a lease TTL expires or the holder crashes | **undecided — pending owner.** TTL, release-on-exit and crash recovery are settled in the lease plan doc, not guessed here |
| a backend binary is missing | the sidecar reports the missing lookup (`FELINUM_AGENT_BIN` or next to the executable) as an error; nothing falls back to a mock stream |

## 7. Wire actions

Commands that rewrite committed bytes. Each is run by a human reviewing a diff, and the gate only ever
reads these files — a check that fetched, merged, or regenerated on its own would turn a red gate into
a green lie.

| Command | Writes | A red means |
|---|---|---|
| `FELINUM_ACCEPT_GOLDENS=1 cargo test -p protocol --test golden_bytes` | `fixtures/protocol/*.ndjson` and `protocol/src/golden.rs`, then fails on purpose so nothing lands unreviewed | every changed byte is a wire-compatibility decision |
| `cargo run -p xtask -- ts-types --write` | `desktop/src/protocol.ts` | the mirror no longer matches the Rust types; `--check` is what the gate runs |
| `cargo run -p xtask -- theme-pin --write` | `tools/theme_pin.txt` | an unpinned `--color-` declaration, which reads red until a human reviews the diff |
| `cargo run -p xtask -- wire-corpus <backend>` | `fixtures/<backend>/` and its manifest ledger | committed frames are immutable — a rewrite is a claim that the backend changed its wire |
| `cargo run -p xtask -- verify` | nothing | at least one check failed; the verdict line counts them |
| `cargo run -p xtask -- laws` | nothing | informational: each law with its owner row, red-case count and effective state |

## 8. Measured today, for reference

Taken 2027-01-02 on this machine (`rustc 1.101.0`): gate `GATE: PASS (29 pass, 0 skip)`, 155 declared
tests, 67 tracked files, 15 locked dependencies, `protocol` on its own with `serde` + `serde_json` as
its only dependencies, `desktop` production build at 326.1 KiB for its largest asset. These are the
numbers a later row has to move, not targets — none of them is a threshold anything enforces.
