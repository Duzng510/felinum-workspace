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
same rule holds in the UI mirror: `timingLine` in `desktop/src/adapter/fold.ts` compares each arm to
`null` and to nothing else, so an unmeasured turn renders as an empty string, a partly measured one renders
only the arms that came back, and a measured zero renders as `0s` rather than a blank. `Number(null)` and
a falsy test are both absent from that function for the same reason a `NULL` and a `0` are absent from
each other in the store.

### Presence, and the one key a typo can hide

Nothing in `protocol/src/record.rs` carries `#[serde(default)]`, so serde's own rules are the whole
contract, and they differ by whether a field can legitimately have no answer:

| Shape | Written wrong | Read as |
|---|---|---|
| a field that always carries an answer (`turn_id`, `outcome`, `timing`, …) | key missing or renamed | refused: `missing field \`turn_id\`` |
| a field that may have no answer (`unit_id`, `lease`) | key absent, or `null` | the same value — absence and `null` agree |
| a key inside `timing` | renamed | refused: `timing` is a nested value and carries `deny_unknown_fields` |
| a key of the record itself | extra, or renamed from an optional field | **ignored** |

The last row is a limit, not a decision. `Frame<T>` puts its payload behind `#[serde(flatten)]`, and a
flattened struct cannot enforce `deny_unknown_fields`: the outer map's leftovers are handed to it as
known keys. So a writer that misspells `unit_id` is read as a solo turn, and `validate` cannot see it,
because absence is a legal answer and the store column is nullable for exactly that reason.

What stands in place of a check: one writer, in this repo, that emits every key (no
`skip_serializing_if`), with `fixtures/protocol/*.ndjson` pinning those bytes so a spelling change has
to cross a golden diff a human reviews. The hole opens for a frame from anywhere else, which is why the
strict key list is named here and lands with the row that accepts a foreign frame.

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

Three boundaries the DDL states rather than assumes:

- `created_at` is store-only. `protocol` declares no clock, so a wire field carrying a timestamp would
  be a second source of ordering truth, owned by whoever serialized the frame. The writer stamps
  arrival; history sorts on that column, not on `record_id`.
- `unit_id` is a bare id. Which handoff card granted the claim is a join through the plan, and a copy
  of that answer here would be free to drift from the card that produced it.
- `validate` is a write gate, not a read filter. It judges a frame on its way into the store; it does
  not re-judge rows that are already on disk, so a later tightening of the rules cannot make yesterday's
  history unreadable. A reader that wants the newer law applies it itself, and says so.

`tokenize='unicode61'` splits on separators and keeps diacritics, which is what Vietnamese bodies need
to stay searchable as written. Accent-insensitive recall and synonym ranking are **not** decided here;
they are store-row questions with a measured query in front of them.

**Retention — owner decision, 2027-01-02.** Every row is kept indefinitely; pruning is a manual act,
never a side effect of a write. No byte budget and no age limit is stated while the store has no measured
size on disk — either number would be invented, and the reference table says `SKIP (chưa đo)` instead.
If a budget ever lands, it falls on the transcript tier first: `record_fts` is an index over
`record.body` and can be rebuilt from it, so dropping the index costs search, not history, and shedding
`body` text costs less than shedding any metadata column. Nothing may silently prune a turn.

## 2. Reference numbers

A law reading a number that was never measured on this repo prints `SKIP (chưa đo)`, never `PASS`. The
numbers and their flags live here, not in a code comment.

| Number | Applies to | State |
|---|---|---|
| `1.88` | `rust-version` floor, law #10 | **measured 2027-01-02**: declared on every member on disk (`process-tree`, `protocol`, `supervisor`, `xtask`); edition 2024 puts a hard `1.85` under it, so a floor below `1.85` cannot be honest |
| `1.65` | the lowest floor the `process-tree` / `supervisor` graph could honestly claim (`libc` 0.2.192) | measured 2027-01-02 — the declared `1.88` sits above it deliberately, so one number covers every member and `supervisor` is not below the path dependency it builds on |
| `520` bytes | law #11, per-entry ceiling in `TOOLS_JSON` | `SKIP (chưa đo)` — reference from another build, never measured against this catalog; headroom unmeasured |
| `85` % of window | auto-compact trigger | `SKIP (chưa đo)` — reference from another build, no row of its own yet |
| `130` s | fuzz wall budget | `SKIP (chưa đo)` — never run on a real workload |
| store size, bytes per record | the retention budget the owner declined to invent | `SKIP (chưa đo)` — no database exists yet, so no row of `docs/status.md` §1 carries a cap |
| lease TTL seconds | lease expiry and orphan recovery | `SKIP (chưa đo)` — the TTL is a floor above the longest turn, and no turn has been measured; see §6 for the mechanism that does not rely on it |
| platform adapter test counts | per-OS spawn tests | `SKIP (chưa đo)` |
| `0o700` dir, `0o600` file | the state directory and every lock inside it | decided 2027-01-02 — not a budget: the locks, the store and the wire captures hold the text of turns taken on this machine, so nothing they land in is group- or world-readable |
| `24` characters | the readable prefix of a workspace lock name | decided 2027-01-02 — the identity is the 16 hex digits after it, so the prefix is a label for whoever opens the directory, not a ceiling a check enforces |
| stop-ladder grace | the wait between rungs in `Running::stop` | **no threshold is enforced** — decided 2027-01-02: the ladder itself carries no default, the caller states the grace, so no law reads a number here. A floor would be one number tuned for one backend |
| `10` s per rung, `runtime::serve::STOP_GRACE` | how long the sidecar waits on an ACP driver that ignores the end of its input | **measured 2027-01-02** against `OpenCode 2.5.1`: the driver exited `0` **`1.5` s** after its stdin closed, with no signal sent. The number is a ceiling on patience for a driver that does not answer, never a turn budget — see `docs/external-backends.md` |
| `250` lines | house-rules file ceiling | not enforced by any gate row; `docs/HOUSE_RULES.md` pins the edition, the check is human review |
| `0` rows | `PANIC_DEBT` — tolerated `.unwrap()` outside `#[cfg(test)]` | measured 2027-01-02: the table is empty, so any new unwrap in a scanned tree is a finding |
| `60` tokens | `tools/theme_pin.txt`, law #12 | measured 2027-01-02 |

## 3. Caps

### On the wire

| Cap | Value | Where it bites |
|---|---|---|
| schema version spoken | `v = 1` (`SCHEMA_VERSION`) | a reader refuses any other `v` before it looks at the payload |
| one object per frame | `\n`-terminated, UTF-8, no other whitespace protocol | `encode_frame` / `Decoder::push` |
| version position | first key of the frame | `Frame` declares `v` before the flattened event |
| frame wrapper | shared by events, cards and records | nothing that travels as a frame gets to pick its own framing |
| handoff surfaces | `protocol::HandoffObject` only | law #13 refuses a card that exists as prompt text |
| a decision about a handoff | `handoff_decision`: the card, the unit, the revision it was answered against, and one of seven verdicts | `Event::HandoffDecision` · `protocol::Verdict` |
| child environment | names only, never values | `HandoffError::EnvNameNotAVariable` |
| cost ceiling | a card sets at least one arm | `HandoffError::NoCostCeiling` |
| turn identity inside a session | `t-<n>`, counting up from `t-1`, allocated by the sidecar and never by the driver | `serve::Live::run_turn` |
| one prompt in flight | a single request is outstanding at a time, and an answer for anything else stops the call rather than being reordered into it | `acp::AcpError::OutOfOrder` |
| credits | stay `null` for an external driver — a provider's currency is not the product's meter | `Timing::credits`, reasoning in `docs/external-backends.md` |
| a frame reaches the parent | written and flushed on its own, so a reader sees progress while the turn runs instead of at the end | `serve::emit` |
| a chunk reaches the terminal | pushed at once: a chunk with no newline is what a line-buffered terminal would otherwise hold back until the next line | `repl::Printer::event` |
| the child's diagnostics | inherited from the terminal, never framed: driver logs cannot arrive on the wire as if they were events | `serve::Live::open` |

### On the machine

What a spawned process is and is not allowed to be. `docs/how-it-runs.md` explains the sequence; this is
the list of limits it enforces.

| Cap | Value | Where it bites |
|---|---|---|
| a child's environment | nothing inherited: `env_clear()`, then exactly the resolved allowlist | `EnvPlan::apply` |
| an allowlisted name the parent lacks | dropped, not invented — a missing variable stays missing | `EnvPlan::resolve` |
| the product's own namespace | every `FELINUM_` name is removed from both the allowlist and the parent | `env::HOST_PREFIX` |
| concurrent sidecars | one per user and one per resolved workspace, refused rather than queued | `LockError::Contended` |
| lock expiry | none: no TTL field exists, the kernel drops the `flock` with the descriptor | `platform::try_flock`, §6 |
| a child's process group | the child leads the group named by its own pid, at spawn | `Group::spawn` |
| stop rungs | two — ask, then end — and the caller states the wait between them | `Running::stop` |
| an ACP driver's environment | twelve names, listed in one place: `PATH`, `HOME`, `USER`, `LOGNAME`, `LANG`, `LC_ALL`, `TERM`, `SHELL`, `TMPDIR` and the three `XDG_*` roots — enough to find its own sign-in state and cache, nothing else this machine carries | `serve::CHILD_ENV` |
| who answers a permission request | the person reading the REPL; in `serve` there is nobody to ask, so the answer is a decline and the turn goes on without the tool | `repl::ask` · `serve::serve` |
| a button the operator pointed at | answered by the `optionId` the agent itself sent, never by a position, so a narrower answer cannot become a wider grant | `acp::Decision::Choose` |
| waiting inside a grace window | polled every `10` ms rather than blocked on | `child::REAP_TICK` |
| platform conditionals | zero outside Linux, in either direction, across a closed tree list | law #1 (`xtask/src/platform.rs`) |

### On an approved plan

What an answer means, and what it cannot reach. One record decides it (`runtime/src/team/approve.rs`) so
a lease gate, a wave runner and a card view all read the same answer instead of each re-deciding what a
nod was about.

| Cap | Value | Where it bites |
|---|---|---|
| what one nod covers | the revision the plan's own bytes prove — not a card, not a session | `Ledger::verdict` → `void_revision` |
| an edit to a plan somebody nodded at | retires every answer given for it, including a re-stamped one | same arm, keyed on `plan.revision != ledger.revision` |
| a plan that does not validate | approves nothing, even under a stamp it can prove | `Ledger::verdict`, first clause |
| an unanswered card | reaches no driver | `Verdict::Undecided`, `Ledger::dispatchable` |
| a unit behind a refusal | reports `blocked` and is not asked again | `Ledger::waiting_on_a_refusal` |
| a unit the batch carried no card for | is nobody's refusal, so it blocks nothing | `Ledger::waiting_on_a_refusal`, the `carried` guard |
| a card wider than its unit | `outside_scope`: a nod covers the plan, not a path the plan never named | `TeamPlanDag::covers` |
| a card naming an ungranted variable | `env_not_granted` — the allowlist is checked against the names the child was spawned with, and is never a grant | `Ledger::new(.., env_granted)` · `serve::Live::env_names` |
| the text a turn runs with | the plan's unit — its objective and its declared paths, never the card's payload | `repl::turn_prompt` |
| the order the batch is shown and run in | one walk: unit order, ties by card id | `team::in_plan_order` |
| a plan file | one `team_plan`, at least one card, every non-blank line a handoff frame | `team::plan::read_plan` |
| a plan with nobody to answer | refused at startup: a served stream declines every card in silence, so it is not given one | `felinum_sidecar::needs_a_reader` |
| when the plan is read | before a lock is taken and before a driver starts, so a file that does not decode leaves nothing running | `felinum_sidecar::session` |
| an input that ends | a refusal, never a default yes | `repl::batch_choice` · `repl::answered_yes` |

## 4. Refusal messages

The literal strings, so a red run can be matched against them instead of paraphrased. `protocol` owns
the text: a caller that reworded it would split one law across two places.

Wire framing (`protocol/src/ndjson.rs`):

| Arm | Message |
|---|---|
| `EncodeError` | `frame did not serialize: <message>` |
| `DecodeError::NotUtf8` | `line <line> is not valid utf-8` |
| `DecodeError::Malformed` | `line <line> is not one json object: <message>` |
| `DecodeError::UnsupportedSchema` | `line <line> declares schema <found>, this build speaks <SCHEMA_VERSION>` — the placeholder renders as the constant, `1` on this build |
| `DecodeError::UnterminatedLine` | `stream ended with <bytes> byte(s) after the last newline: a frame was cut in half` |

Session record (`protocol/src/record.rs`). The identity fields are the record's own law; everything
about trust is borrowed from the handoff rules, so a record can never be laxer than the card that
produced it. Because the check is shared rather than copied, a rule the cards tighten applies to every
record written after it; a row already on disk keeps the answer it gave under the law of its own day.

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
| `RevisionNotDerived` | `` `<stated>` is not this plan's own digest: stamp the revision as <digest>`` |
| `UnknownUnit` | ``card cites unit `<id>`, which this plan does not declare`` |
| `RevisionMismatch` | ``unit `<id>` is approved under <card_rev> but the plan is <plan_rev>`` |
| `ScopeOutsidePlan` | ``unit `<id>` reaches path(s) <a, b> outside the approved revision: re-plan and ask again`` |

Locks (`supervisor/src/locks.rs`): the words a sidecar prints when it is refused its own start.

| Arm | Message |
|---|---|
| `LockError::Contended` | `` `<path>` is held by another instance: one sidecar per workspace, not two racing one tree`` |
| `LockError::NoStateHome` | `no state directory to hold a lock in: <reason>` |
| `LockError::Unavailable` | `` `<path>` could not be locked: <message>`` |

The `<reason>` above comes from the state-directory lookup (`supervisor/src/platform.rs`), and none of its
three strings quotes a path — the caller writes a log line, not a fixture:

| Case | Message |
|---|---|
| `XDG_STATE_HOME` set but relative | `` `XDG_STATE_HOME` is set but is not an absolute path`` |
| neither variable set | ``neither `XDG_STATE_HOME` nor `HOME` names a directory`` |
| the directory could not be made | `the state directory could not be created: <error>` |

`Unavailable` is never folded into `Contended`: a file that could not be opened is not evidence that
somebody else holds it, and calling it contention would blame the other sidecar for a filesystem problem.
The same separation runs the other way — a workspace path that does not resolve is `Unavailable`, because
nothing could be holding a lock on a tree that is not there.

The stop ladder (`supervisor/src/child.rs`) answers with an outcome rather than an error, so the only text
it produces is the case where the machine did not answer at all:

| Outcome | Message |
|---|---|
| `Exited` / `Terminated` / `Killed` | none — the rung that worked and the code the child left are the whole answer. `code: None` means a signal ended the process, which is a different fact from an exit status of `0` |
| `Unconfirmed` after a refused signal | `the group would not take the request: <error>` · `the group would not take the end: <error>` |
| `Unconfirmed` after both rungs | `the direct child is still running after the group was killed` |

A signal into a group that is already empty is not a refusal: `group_gone` reads it as the caller racing
its own child's exit, and the ladder reports the exit it observed instead.

The sidecar (`runtime/`) speaks to two audiences from one session, and the split is deliberate: why a
session failed is a machine-facing English sentence a parent process can log, and what a person reads in a
terminal is Vietnamese.

`runtime/src/serve.rs` — `OpenError`, the reason a session was not opened:

| Arm | Message |
|---|---|
| `OpenError::Start` | `the driver would not start: <error>` |
| `OpenError::Refused`, a revision named | `<agent> speaks protocol version <found>, this build speaks 1` |
| `OpenError::Refused`, no revision | `<agent> named no protocol version, so nothing was agreed to refuse` |
| `OpenError::Protocol` | `the handshake failed: <error>` |

`runtime/src/acp.rs` — the same client, one request in flight, and what it does when the stream disagrees:

| Arm | Message |
|---|---|
| `AcpError::Transport` | `the pipe to the agent failed: <error>` |
| `AcpError::UnexpectedEof` | `the agent closed its output mid-answer` |
| `AcpError::UnusableFrame` | `a frame arrived that is neither answer nor request: <line>` |
| `AcpError::OutOfOrder` | `an answer came for <found> while request <expected> was still outstanding` |
| `AcpError::AgentError` | `the agent refused with code <code>: <message>` |

`runtime/src/repl.rs` — the operator's own lines. `ready` and `refused` are the contract of the row that
opened the first backend: a driver that changed its revision is noticed by whoever reads these, and by
nobody else, so both are pinned character for character.

| Case | Line |
|---|---|
| session opened | `ready · <name> <version> · acp/<revision> · hồ sơ <session-id> · <option>=<current> …` |
| driver named no revision | the revision segment reads `acp/?` |
| driver announced no name and no version | that segment is left out — `ready · acp/1 · hồ sơ s` — because a gap where a name belongs reads as a name |
| revision mismatch | `refused · <name> trả về acp/<found>, bản này nói acp/1 — không gửi prompt nào` |
| no revision named | `refused · <name> không nói phiên bản giao thức — không gửi prompt nào` |
| a refusal with no name to show | `<name>` becomes `trình không tên` |
| any other failure to open | `refused · <OpenError text> — không gửi prompt nào` |
| the operator ended the session | `— tạm biệt` |

Nothing in a `ready` line comes from a guess, and no machine path appears in one: a workspace travels as
its leaf label, never as the directory.

What each frame of a turn becomes on screen (`repl::line_for`):

| Frame | Terminal line |
|---|---|
| `tool_call` | `· đang chạy <tool> <args>` — the argument text is absent when the driver sent none, so the line never ends in a space |
| `tool_result` | `· <tool>: <word> — <first 120 characters of the summary>`, where `<word>` is `xong`, `lỗi` or `bị cắt`; the summary is omitted when empty |
| `log` | `· <message>`, `! <message>`, `!! <message>` by level |
| `turn_finished` | `— <word>[ · <n>s][ · <n> token][ · <n> credit]`, where `<word>` is `xong`, `lỗi` or `đã hủy` — an arm that was never measured is absent, not `0` |
| `stream_closed` | `— luồng đóng: <word>` |
| `stream_open` · `turn_started` · `text_delta` | no line — answer text prints as it arrives, and a session that opened is already announced by `ready` |

A turn that ended in failure without producing a single frame gets one line from the loop itself
(`!! <message>`); a failure that produced frames gets none, because the frame already said it and an
operator who reads the same failure twice cannot tell whether two things went wrong.

A permission request asks in the terminal, listing the buttons in the order the driver sent them:

```
cần phê duyệt: <title>              (“(lệnh không tên)” when the driver sent no title)
  1. <option name>                  (an option with no name is listed by its kind)
  2. <option name>
  chọn số, y để cho phép một lần, n để từ chối (Enter = từ chối)
```

A number answers with the `optionId` of that button, `y` allows once, and everything else — `n`, an
unparseable answer, a number outside the list, end of input — denies. An agent that offered no buttons is
said so in the question itself, and the answer is a decline.

### A `--plan` session

The plan question is asked once for the batch, whatever the batch holds, and every card is listed in it
once. The numbers are the whole interaction: `1` nods the revision, `2` asks card by card, anything else —
`3`, an empty line, an input that ends — refuses. Nothing defaults to yes.

```
plan · <plan_id> · <n> unit · sha256:<4 hex>… — sửa plan là đổi hash, phê duyệt cũ mất hiệu lực
cần phê duyệt · <n> bàn giao trên plan <plan_id>
  <card_id> → <driver> · [write <a, b> · read <c>] · lease <mode> · <lane> · jail <jail> · egress <egress> · cap <s>s[/<t>t][/<c>c] · env <A,B>
  1. duyệt cả plan  2. từng bàn giao  3. từ chối  (Enter = từ chối)
```

- a unit with neither a write nor a read path renders its scope as `không phạm vi`, and a card with no arm
  of `cap` set shows no `cap` segment at all — an unset ceiling is absent, not `0`;
- the revision is the digest the plan's own bytes prove, shortened to four hex digits and an ellipsis. The
  full stamp rides the wire frames, never the terminal line;
- in the per-card path each card is asked with `  duyệt <card_id>? y = duyệt, n = từ chối (Enter = từ chối)`,
  in the order the units run — which is the order `dispatchable` will hand them to a driver;
- every card's answer is written to the stream before a driver is asked for anything, as
  `· bàn giao <card_id>: <word>`; a card that was refused or blocked is in that record too;
- a batch that cleared nothing prints `— không bàn giao nào chạy`, so an answered-but-ran-nothing session
  is not the same silence as a session that ended;
- a card whose unit the plan does not carry gets
  `!! bàn giao <card_id> cites unit <unit_id> the plan does not carry` and no turn.

| Verdict on the wire | Word the operator reads |
|---|---|
| `approved_revision` | `đã duyệt` |
| `denied` | `từ chối` |
| `blocked` | `bị chặn` |
| `void_revision` | `hết hiệu lực` |
| `outside_scope` | `ngoài phạm vi` |
| `undecided` | `chưa quyết` |
| `env_not_granted` | `không cấp biến môi trường` |

The turn a cleared card runs is prompted with the plan's unit, not the card's payload:

```
<objective> (đơn vị <unit_id>)
write: <path, path>
read: <path, path>
```

A plan reaches this only from a file, and a file that half-reads is refused before a driver is started. The
machine-facing refusals (`runtime/src/team/plan.rs`, `runtime/src/bin/felinum_sidecar.rs`):

| Case | Message |
|---|---|
| a line that is not a handoff frame | `<path>:<line> is not a handoff frame: <decode message>` |
| a second plan in one file | `<path>:<line> states a second plan for one session` |
| a card the wire refuses | `<path>:<line> card <card_id>: <handoff message>` |
| a plan that cannot prove its own stamp | `<path>:<line> plan <plan_id>: <handoff message>` |
| a file with no plan | `<path> carries no team_plan` |
| a file with no card | `<path> carries no handoff card to approve` |
| a plan file that cannot be read | `refused · <path> is not readable: <error>` |
| a plan handed to a served stream | `refused · --plan needs a person to answer; --serve has nobody to ask` |
| `--plan` with no file | `usage: --plan needs a plan file` |
| `--plan` given twice | `usage: one --plan per session, given twice` |

`<line>` counts from one, so the number names the line a person can open and fix. A blank or whitespace-only
line is skipped rather than refused: a hand-edited file has trailing whitespace, and a plan that fails on it
teaches the operator nothing about their plan.

`felinum-sidecar` exits `0` when the last turn completed, `1` when a session was refused or a turn failed,
and `2` on a usage error — the three codes L02 allocates, and no others.

Platform law (`xtask/src/platform.rs`), printed by the gate as `<path>:<line>: <finding>`:

| Finding | Message |
|---|---|
| a branch on a target this build does not have | `#[cfg] branches on <key> = "<value>", which is not a target this repository builds for` |
| the same, spelled without a value | `#[cfg] branches on <word>, which is not a target this repository builds for` |
| a platform key the law cannot read a value from | `#[cfg] branches on <key> without a value this law can read; Linux is the only target` |
| a negated branch, which fails the same way | `#[cfg(not(…))] gates out <word>, which only ever takes one way on a Linux-only tree: <detail>` |
| a Rust tree missing from the closed scan list | `<tree> holds Rust source and is outside SCAN_TREES, so law #1 never reads it` |
| a snapshot with nothing to read | `law #1 read no Rust source, so no platform branch was checked` |

The last row exists because an empty input is the easiest way for a scan to look clean: a gate that
silently skipped a crate would print `PASS`, so a run that read no source is itself the finding.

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

What the scan lines above actually cover, stated because a green line is easy to read as more than it is:

- the scan walks `git ls-files`, so it reads tracked content. A file that is not staged is not scanned;
  the proof is the gate run on the commit that adds it, which is why the check counts files in its own
  output line.
- a machine-path finding needs a name after the prefix, which is what keeps law prose (`/home/...`) out of
  the list. It also means a path spelled with a doubled separator inside a source string literal is not
  matched today — a test fixture that writes such a path passes the scan while the decoded value holds a
  real absolute path.
- both limits are the raw-form boundary `AGENTS.md` already declares in its exceptions list; the byte-level
  forms and the escaped spellings land with the row that opens the compacted and base64 forms.

## 5. Egress: the choice, recorded once

SPEC leaves two shapes on the table for a name that resolves to both public and private addresses —
block the name outright, or dial only an answer that passed policy. **Owner ratified 2027-01-02: dial
only an answer that passed policy.** One lookup, every answer checked, socket opened to the checked
address; a name is never the thing the policy judges, because a name can answer differently on the next
lookup. Blocking by name stays available on top of that (a deny list of hostnames is a policy input, not
the invariant), but the invariant is the address.

The choice is fail-closed and it stays reversible up to the row that lowers the dial path: nothing here
opens a socket, and the enforcement is the egress test table, which lands before any transport does so it
can be seen red first.

Two consequences already stand with it: an owner-pinned address dials directly and prints as pinned, and
free-text `localhost` still resolves and still prints the address it resolved to.

What the dial row has to carry with it, written down now so it is not rediscovered mid-implementation:

- an owner-pinned address dialed directly still keeps the original hostname for TLS SNI, for the HTTP
  `Host` header, and for certificate validation — pinning the destination does not replace the name the
  peer's certificate was issued for, and a dial that drops it either breaks TLS or quietly stops
  checking it.
- the resolved family is not a choice the policy gets to skip: an address that passes as IPv4 has to
  pass, fail and print the same way as the same address as IPv6, including the v6-mapped and v4-compat
  spellings that a naive check reads as public.

Loopback earns no exemption from resolve-once. Enforced by the egress tests when the dial path exists,
declared here before it does.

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
| a lease expires or the holder crashes | **owner decision, 2027-01-02**: a wall-clock TTL alone never owns this — the sweep in the section below releases the lease and writes the release into the record, instead of deleting the row |
| a backend binary is missing | the sidecar reports the missing lookup (`FELINUM_AGENT_BIN` or next to the executable) as an error; nothing falls back to a mock stream |
| a sidecar dies while holding a lock | the kernel closes the open file description and the `flock` leaves with it — there is no stale lock to expire, sweep or delete, because no lock row was ever written |
| the machine loses power mid-turn | the same as a kill: neither lock survives, and the stream ends with no `turn_finished` frame — which is already how a backend that died before finishing reads |
| a child ignores the request | the ladder escalates to the unignorable signal, sent to the **group**, so the forks the child made go with it |
| a child answers neither rung | `Unconfirmed` comes back and is reported as such — a stop nobody observed is never rendered as a clean one |
| a signal finds the group already empty | read as success (`group_gone`): the caller is racing its own child's exit, and the ladder reports the exit it saw instead of an error |
| a workspace path does not resolve | `Unavailable` carrying the kernel's reason, not `Contended`: a tree that is not there cannot be held by somebody else |
| the sidecar dies before running the ladder | the group survives with nobody left to signal it. The group id equals the child's pid, so whoever knows what was started has one number to signal by hand; nothing automated does it yet. The sweep below closes it, with the lease row |

### Losing a sidecar without leaving a lock

A sidecar can be refused a start but never forced to clean up after its own death, because a process that
is killed gets no chance to clean anything up. So the two locks are not records that have to be corrected:
each is a held kernel lock, and the failure mode is handled by whatever releases a descriptor — the
process exiting, in any direction.

That is exactly why neither lock carries a time-to-live. A TTL would be a claim, made by a clock, about
another process that is still running, and the two disagree in the direction that loses work: a sidecar
whose lock expired while it was still writing would let a second one into the same tree.

The group is a different case, and the honest statement is the last row above: creating a process group
makes a child **stoppable by one signal**, not self-cleaning. Nothing today walks the groups a dead
sidecar left behind. The row that turns that into an automatic recovery is the lease sweep, because it is
the row that already has to answer "is this holder still this holder" without trusting a clock.

### Losing a lease without trusting a clock

**Owner decision, 2027-01-02.** A lease counted down in wall-clock seconds is the wrong owner on a laptop:
suspend freezes a process without ending it, and a clock that jumps forward after a wake declares every
live lease expired. A holder is therefore proven by facts a stale row cannot match by accident, and the
TTL is only one of them:

- the `pid` **and** that process's start time (or the holder's instance token) — a recycled pid reuses
  the number, not the pair;
- the machine's `boot_id` — a row written before a reboot is not a lease held now;
- a heartbeat that proves liveness and authorises nothing by itself;
- a sweep at startup that releases the rows whose holder fails all of the above.

Recovery is an event, not an edit: the sweep records the release against the row, so the row still answers
which work-unit ran and how it ended. A silent delete would make a killed turn and a turn that never
started read the same, which is the one thing this store exists to distinguish.

The number of TTL seconds stays unmeasured (§2) until the longest real turn is measured; when it lands it
is a floor above that measurement, and the sweep does not depend on it. `T013` lands the mechanism with the
single-writer gate.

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

Taken 2027-01-02 on this machine (`rustc 1.101.0`), on the committed tree with `GATE: PASS (31 pass, 0 skip)`
— no check prints `SKIP` any more, every one of them has a row that is `DONE`: 300 declared tests (64 in the
`protocol` library, 23 of those on the handoff rules and 14 on the record, plus 10 golden-byte; 5 in
`process-tree`, 16 in `supervisor`, 92 in `runtime` — 16 of them on the approval ledger and the plan reader —
and 7 in the sidecar binary, 106 in `xtask`), 91 tracked files, 101 files on disk outside `target/`, `.git/`,
`node_modules/` and `desktop/dist/`, 37 Rust sources, 16 packages in the root lock beyond the five workspace
members, `protocol` on its own with `serde` + `serde_json` as its only dependencies, `desktop` production
build at 326.1 KiB for its largest asset. These are the numbers a later row has to move, not targets — none of
them is a threshold anything enforces.

## 9. Follow-ups after PR #12 (head 450829a)

Three things the row proved without settling. Each rests on a measurement taken on this machine, and none of
them is a threshold anything enforces.

1. **The stop ladder's first rung is not pinned at its own layer.** `supervisor/src/child.rs:204`
   (`a_child_that_answers_the_ask_needs_no_second_rung`) asserts `Stopped::Terminated { code: None }` at
   line 208, and a rung records *where a death was confirmed* rather than which signal was sent — so sending
   the end instead of the request at that rung leaves the assertion satisfied. A mutation plant proved it:
   the swap kept the test green. The guarantee is currently pinned one layer up, in `runtime`'s sidecar
   test, where the scripted driver answers the ask with its own exit code and `code: Some(0)` is the
   witness. A direct proof inside `supervisor` still has to be written.
2. **Cancel mid-turn against a driver that joins a daemon.** Closing the child's input ended the ACP process
   about a second later in both captures, and the group stop was never exercised against a detached
   descendant: `opencode-cli serve --service` was already running three hours and seventeen minutes before
   the measured turn, which attached to it rather than starting it. Whether a group stop reaches a daemon
   the driver puts in its own session is unobserved, and it belongs to the row that cancels a turn
   mid-flight.
3. **No ceiling on the handshake, and no bounded timeout in the harness.** `Live::open` (`runtime/src/serve.rs:112`)
   blocks on the read with no deadline, so a driver that answers `initialize` slowly holds the session open
   indefinitely. The only field marks are `session/new` at 2 s warm and 5.4 s cold, and one counting turn
   that took 72 s end to end with its shell call spanning 7 s to 72 s and 10571 tokens reported. **No ceiling
   is chosen: the number stays `SKIP (chưa đo)`, and the `sh` fixture's speed is not a substitute for a
   measured one.** Related and separate: the test harness has no wall of its own, which is why a plant that
   removed the end-of-input check spun on a closed pipe for 31 minutes before it was killed. A bounded
   timeout makes that class of regression fail in seconds instead of hanging a CI job.

## 10. Follow-ups after T012 (head 16c9ae0)

What the approval row built without settling, and the two properties its mutation sweep could not reach.

1. **The desktop discards every answer an operator gives.** `desktop/src/adapter/fold.ts:34` folds the
   eight frames a turn produces and has no `handoff_decision` arm, so a `--plan` session streamed into the UI
   loses the record the terminal just wrote: the type exists in the mirror
   (`desktop/src/protocol.ts:30`), the frame arrives, and it is dropped. The row that wires real data into the
   UI (`T033`) owns the fold and the view together — a fold with nothing to render it would be a second change
   to the same file.
2. **One stamp, two spellings.** `desktop/src/data/mock.ts:366` shows a revision as `rev 3 · 8f3a91c2`, eight
   hex digits, while the terminal now shows `sha256:8f3a…` — four digits and an ellipsis — because the
   operator is meant to compare the header against the file they were given. The mock predates the ledger;
   whichever form survives has to be the one both ends print, and the pin for it belongs to the row that puts
   the plan in front of a person in the UI.
3. **Nothing in this repository writes a plan file.** `--plan` reads NDJSON off a path, and the frames it
   accepts are the ones law #13 pins, but no producer exists: the store (`T014`) does not hold a plan yet and
   the desktop has no authoring surface. So the row proves the *reading* of an approval and not the life of a
   plan from draft to dispatch. The first real `--plan` run is the witness that the shape this row accepted
   is the shape something can actually emit.
4. **No live `--plan` session has been driven.** Every test hands `run_plan` a scripted `turn` closure; the
   capture in `docs/external-backends.md` was taken without a plan. What remains unobserved is the ordinary
   version of it — a batch of real cards against OpenCode, one refused in the middle, and what the driver
   does with a session whose first turns never arrived.

Two properties the sweep could not reach, stated because they are the reason the tests are shaped the way
they are:

- the plan file is read *before* the locks are taken and before a driver starts, so a file that does not
  decode cannot leave a session running behind a question nobody was asked. That is a sequence, not a branch:
  no text plant expresses it, and only a run against the real filesystem witnesses it.
- the question is flushed to the writer before the answer is read. A `Vec` writer in a test cannot observe a
  flush, so `a_batch_answer_is_asked_once_and_the_reader_that_ends_refuses` proves the weaker and checkable
  thing instead — that the bytes of the question reached the sink before the reader was asked — through a
  writer that counts what it has been given at the moment of the read.
