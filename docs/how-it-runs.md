# How it runs

One page that follows work from the moment it is asked for to the moment nothing of it is left running.
Each step names the crate that owns it, so a reader with a bug report knows where to look before opening
a file. The literal strings — refusal messages, caps, recovery rows — are in `docs/status.md`; this page
is the sequence, not the contract.

## The pieces

| Piece | Owns |
|---|---|
| `process-tree` | the process group a child leads, and the only way to signal it |
| `supervisor` | the two locks, the child's environment, the spawn and the stop ladder |
| `protocol` | the frame every step travels in, and the record a finished turn leaves behind |
| `runtime` | the sidecar itself: the ACP client, the turn, the REPL, and the framed loop a parent drives |
| `desktop/` | the window: asks for work, streams what comes back, offers the stop |

Dependencies run one way. `supervisor` calls `process-tree` to start something and never the reverse;
neither reads `protocol`, so a change to the wire cannot break the code that stops a runaway child.

## Before anything starts: two locks

Two questions get answered at startup, and each has exactly one file as its answer.

| Lock | Question | Held by |
|---|---|---|
| `instance.lock` | is another sidecar already running as this user? | `flock` in `$XDG_STATE_HOME/felinum/` |
| `workspaces/<name>-<hash>.lock` | is another sidecar already working in this tree? | `flock` in the same directory, one file per resolved workspace |

Both are `flock(LOCK_EX | LOCK_NB)` on a file the process keeps open. That choice buys the hard part:
the kernel owns expiry, so a sidecar that is killed, crashes, or loses power leaves no lock behind. This
is why neither lock carries a time-to-live — a TTL here would be a guess about another process, and a
clock is not evidence about it. The per-file lease is a different object, because a lease has to survive
the sidecar restarting; that one is covered by the identity-and-sweep rule in `docs/status.md` §6.

Contention is a refusal, never a queue. A second sidecar told to work in a locked tree exits with
`Contended`; waiting would look identical to working, and then two turns would land on one checkout.

The workspace is named by the resolved path, not the string that was typed: a symlink, a nested checkout
and a renamed directory each get their own file, and the readable prefix of the name is only there so a
human opening the directory can guess what holds it.

## What the child is allowed to see

A child never inherits the environment it was launched into. `EnvPlan` resolves a list of **names**
against the parent's actual environment and hands the child exactly those, after `env_clear()`:

- the list a driver is spawned from is the driver's own (`serve::CHILD_ENV`), resolved once when the session
  opens; a handoff card carries names only — never values — and is *checked* against that resolved list
  rather than adding to it (`docs/orchestration.md`);
- every name starting with `FELINUM_` is dropped on both sides, so the product's own settings cannot
  reach a backend that would then read them back as its own;
- a name the parent does not carry is dropped rather than invented, so a typo in an allowlist produces a
  child that lacks a variable — visible — instead of a child with an empty one — mysterious;
- the resolved list is sorted, so two runs of the same plan start two children in the same state.

The point is not secrecy for its own sake. The desktop holds provider tokens the sidecar has no reason to
pass on, and a backend CLI that inherits a token tends to use it whether or not anyone authorised that.

The first list this ships is `runtime`'s: twelve names for an ACP driver (`serve::CHILD_ENV`) — the four
that locate a user, the locale and terminal, `TMPDIR`, and the three XDG roots. A driver needs `HOME` and
its own XDG state to find the sign-in it already has; it needs nothing else this machine happens to
carry. Adding a name to that list is a change to what a backend can read, not a convenience.

## The one place a child is born

Everything that runs a program goes through `process-tree`, which makes the child the leader of a new
process group at the instant it is created — before any program of its own can fork. Two consequences
hold the design together:

- the group id equals the child's pid, so the number a log line records is the number that must be
  signalled;
- the caller gets no handle to the raw process, only to the group. Stopping one process of a tree is
  not offered, because it does not work: the grandchildren stay behind with the machine still paying for
  them.

Anything the child forks inherits the group, so one signal empties it. That is the whole reason the
adapter exists.

## Before a turn: what was approved

A handoff reaches a driver through an answer, not through a file that happened to exist. The sidecar reads
the plan and its cards off NDJSON (`--plan <file>`), decodes every line through the same type law #13 checks
committed frames with, and refuses the file — before taking a lock or starting a driver — if a frame does not
read back, if a second plan appears in it, if a card states something the wire refuses (an absolute path, no
ceiling, a lease outside its scope), or if the plan cannot prove its own revision.

Then one question covers the batch: the plan's id, how many units it holds, the revision its own bytes prove,
and one row per card. `1` answers for the whole revision, `2` asks card by card in the order the units run,
and anything else — including an input that ends — is a refusal. The answer is recorded on the stream as a
`handoff_decision` frame for every card, the ones that ran and the ones that did not, and only then is a driver
prompted, once per cleared card, with the text the *plan* states for that unit.

Two consequences are worth holding onto. A nod attaches to a revision, so editing the plan retires the answer
given for it rather than inheriting it; and the turn text comes from the plan, so a card cannot widen a run by
what it claims about itself. What this step does not do is acquire the lease a card claims or halt a turn at
the ceiling it states — `T013` owns both — and `docs/status.md` §3 lists the limits the approval does enforce.

## A turn

```
ask → lease/lock → spawn (own group, planned env) → frames upstream → end of stream → one record
```

The sidecar writes newline-terminated JSON objects; the desktop reads them and folds them into the
transcript it renders. One frame is one object, `v` is the first key, and a reader that does not speak
that version refuses the line before it looks at the payload — a stream that continues past an
unparseable frame is out of sync with its writer, which is worse than stopping. Each frame is flushed on
its own, so progress is visible while the turn runs rather than after it.

Outward, the same turn is a different protocol. `runtime` speaks ACP to the child: JSON-RPC objects, one
per line, over the child's stdin and stdout — `initialize`, `session/new`, then one `session/prompt` per
turn while `session/update` notifications stream back. Nothing of that traffic reaches the parent; the
parent sees `protocol::Event` frames and nothing else, which is what lets a second backend be added
without the desktop learning a new shape. Two consequences of that separation are worth naming here:

- the turn identifier is the sidecar's, not the driver's: `t-1`, `t-2` in the order prompts were given. A
  driver that restarts mid-session cannot rename a turn that already has frames on the wire;
- a permission request from the driver is answered by whoever is watching. In the REPL that is the person,
  shown the buttons the driver itself listed and read back by the `optionId` they point at. In a framed
  session there is nobody, so the answer is a decline and the turn continues without that tool — silence
  is not consent, and a background turn that quietly gained a shell is worse than one that said no.

The turn ends three ways: it finishes, it hits a ceiling it was given, or somebody stops it. All three
leave a row in the store, and an absent cost figure stays absent rather than becoming a zero.

## Stopping

Stopping is a ladder, and the caller supplies how long to wait between rungs — the ladder itself carries
no default, because a grace period tuned for one backend is wrong for the next. What the caller does
before the ladder exists: for an ACP driver, the sidecar closes the child's input first. A driver that
reads its stdin takes that as the request and leaves on its own, so no signal is sent to a group at all.
`runtime` states the wait it owes the ladder (`serve::STOP_GRACE`, ten seconds per rung); the driver
captured in `docs/external-backends.md` exited `0` one and a half seconds after its input closed, so the
number bounds a driver that ignores the request rather than describing one that answers it.

| Rung | Signal | Outcome if it works |
|---|---|---|
| already gone | none | `Exited` with the code the child left |
| close the input (ACP drivers only, before the ladder) | none — the write end is dropped | the driver exits, and the ladder sees `Exited` |
| ask | `SIGTERM` to the group | `Terminated` |
| do not ask | `SIGKILL` to the group | `Killed` |
| neither answered | — | `Unconfirmed`, stated as such |

`SIGKILL` cannot be refused, so a child that survives it is a fact about the machine, not about the
signal, and the ladder reports `Unconfirmed` rather than claiming a stop it did not observe. A signal to
a group that is already empty is not an error worth reporting either: the caller is racing its own
child's exit, which is a normal result of asking something to stop.

The desktop's stop chord drives this ladder. What the chord is, and where it is bound, is the chord table
in `docs/SPEC.md` §8 — an open owner decision; the mechanism underneath it is the one above, and it is
what the tests in `supervisor/src/child.rs` exercise.

## When the sidecar itself dies

The locks go with it: `flock` lives on the open file description and the kernel closes those on process
death. Nothing reads a lock file to decide whether a sidecar is alive, and nothing has to remember to
clean one up.

The boundary of that promise is a fork, not a process. A fork of the holder that has not reached its
`exec` yet carries the same descriptor, and the claim stays alive until that copy closes — so a release
at shutdown can be a heartbeat slower than the `close` that caused it. The lock file is opened
close-on-exec, which is what bounds the window to the space between `fork` and `exec` rather than the
lifetime of whatever the child goes on to run.

The children do not go with it. A group makes a child stoppable; it does not make it self-cleaning. If
the sidecar is killed without running the ladder, its children keep running in a group nobody signals, and
the only handle left is the group id — the same number as the child's pid. Nothing walks those groups
automatically yet; the recovery that does is the lease sweep, and it lands with the row owning the lease.

## The law that keeps this Linux-only

`process-tree` and `supervisor` are the crates most likely to attract a `#[cfg]` for another platform,
because they are where syscalls live. Law #1 reads the compiler's own conditionals in the closed tree
list and refuses any branch on a target this repository does not build for — in either direction, so
`#[cfg(not(unix))]` is as much a finding as `#[cfg(target_os = "windows")]`, and a new Rust tree that is
not in the list is a finding too, since an unscanned tree is exactly where a branch would hide.

Naming another system in prose, in a string, or in a comment is not a platform branch: only what the
compiler evaluates gates a build. The other half of law #1 — the `OS_ALLOWED` table, which counts each
place a platform adapter is written down instead of avoided — lands with T022.

## What exists now

| Present | Not yet |
|---|---|
| group spawn, group signal, liveness that reads past a zombie | a second platform, by law |
| instance and workspace locks | the per-file lease and its sweep (T013) |
| environment resolution and `env_clear` | an environment a card can widen — a card's allowlist is checked against the granted names, never spawned from (the check landed with T012) |
| the stop ladder and its four outcomes | the Tauri command and chord that call it (T032, T033) |
| the frame and record shapes, pinned by golden bytes | the store those records land in (T014) |
| the ACP client, one framed session, the REPL, and the `felinum-sidecar` binary | a second backend — one page and one PR per CLI (T026) |
| one real turn captured through a driver, in `docs/external-backends.md` | the wire corpus and its ledger, which is what makes a capture a gate input (T014, law #7) |
| law #1's `#[cfg]` half | law #1's `OS_ALLOWED` half (T022) |
