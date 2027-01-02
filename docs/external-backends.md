# External backends

One section per driver, in the order the roadmap opens them, and each section is written from a capture taken on
this machine rather than from a vendor's documentation. A claim is either a line of that capture or
something the code does with that line; where a driver was silent about a case this build handles, the
case is named as unobserved instead of assumed. The questions each capture has to answer are the last
column of the table in `docs/SPEC.md` §5.

A turn on a real backend spends the owner's quota, so the default for these pages is a handshake capture —
`initialize` and `session/new` cost nothing — and a full turn is run only when a row's acceptance
condition asks for one. Committed frames as gate input are law #7's job and land later; until then this
page is where a driver's behaviour is recorded.

## OpenCode

Measured 2027-01-02, on `OpenCode 2.5.1`, from two real turns of one work-unit: the first through a
hand-written probe, the second through the sidecar binary this repository builds.

| | |
|---|---|
| Driver name on the wire | `OpenCode` |
| Version seen | `2.5.1` |
| Transport | ACP, JSON-RPC 2.0, one object per line over the child's stdin/stdout |
| Revision agreed | `protocolVersion: 1` — the revision this build speaks, so the session opened |
| Command | `opencode acp` |
| Sign-in | `opencode auth login`; `opencode auth list` answers which profiles are stored |

### Getting to the binary

`docs/SPEC.md` §5 asks this driver's capture one question: whether the binary is reachable on `PATH`.
**It is not**, and that answer is what shaped discovery in `runtime/src/backend.rs`.

The name resolves to a shell function in the interactive rc file, not to a program in any `PATH`
directory. The desktop application ships a versioned CLI bundle, and a process launched without a login
shell — which is what a sidecar is — finds nothing to launch. The sidecar therefore takes
`--backend opencode --program <path>`: discovery walks `PATH` first, and `--program` is the documented
way to name a bundle that `PATH` does not carry.

The bundle path itself is a machine fact and is not written into this repository — not here, not in a
fixture, not in a test. A capture that carried it would be a home path in tracked content, which the
secret and machine-path scan (`L17`) refuses, and it would be wrong on the next machine anyway.

The sign-in state was already present, so no login was run by this build. The `authMethods` entry the
driver advertises (`opencode-login`, described as "Run `opencode auth login` in a terminal") is an
instruction for a person; the sidecar never runs it and never reads the profile it creates.

### What the handshake reported

`initialize` answered in half a second with a capability set wider than anything this build uses:

| Field | Value | Used by this build |
|---|---|---|
| `loadSession` | `true` | no — resume is a later row |
| `mcpCapabilities` | `http: true`, `sse: false` | no |
| `promptCapabilities` | `embeddedContext: true`, `image: true` | no — a plain text prompt is sent |
| `sessionCapabilities` | `additionalDirectories`, `close`, `delete`, `fork`, `list`, `resume` | no — only `new` and `prompt` are called |
| `_meta.steering` | `supported: true` | no — steering means mid-turn input, which the loop does not model yet |
| `agentInfo` | `OpenCode 2.5.1` | yes — it is the name in the `ready` line |

`session/new` came back after roughly five seconds with three config selects, and their current values
are the tail of the `ready` line:

| Option | Current | Offered |
|---|---|---|
| `model` | `opencode/deepseek-v4.1-flash-free` | ten ids, all of them free-tier |
| `effort` | `default` | `low`, `high`, `max`, `default` |
| `mode` | `build` | build/plan-style modes |

Nothing here is chosen by the sidecar. It reads whatever the driver came up with and prints it, which is
the only way a session that started on an unexpected model is visible in a log line.

### How a turn was mapped

The turn below ran one shell command. What the driver sent, in order, and what the sidecar makes of it:

| `sessionUpdate` | Became |
|---|---|
| `agent_thought_chunk` | `log` at `info`, message prefixed `reasoning: ` — reasoning is not answer text and does not belong in the transcript |
| `agent_message_chunk` | `text_delta` |
| `tool_call` | `tool_call`, `status: pending` |
| `tool_call_update` | `tool_result` once the update carries `status: completed`; an interim update is not a result |
| `usage_update` | `log` at `info`, `context <used> of <size>` |
| `available_commands_update` | nothing on the wire; the REPL says `an update this build does not carry: available_commands_update` |
| `session_info_update` | `log` at `info`, `title: <title>` |
| prompt response `usage` | `turn_finished.timing.tokens` from `totalTokens` |
| prompt response `stopReason` | `turn_finished.outcome` |
| prompt response `cost` | **not mapped** — see finding 4 |

### Findings

**1. No permission request was issued for a shell command.** Over a real turn in which the driver ran
`ls`, not one `session/request_permission` frame arrived — the tool call appeared, updated, and
completed. Whatever gatekeeping that driver does happens inside itself, before ACP sees anything. Two
consequences are worth stating plainly: the decline path in `serve` mode and the prompt path in the REPL
are **untested against this backend**, and the approval surface the product plans to show (T012) cannot
be built on the assumption that an external CLI asks. The frame shape is implemented because the
protocol defines it, and it is exercised by the contract tests and a scripted driver, not by OpenCode.

**2. An identical `tool_call_update` arrived twice** (7.7 s and 7.8 s in the capture, same payload). A
consumer that appends on every update shows the same tool twice, so `tool_result` is keyed by `call_id`
and the fold in `desktop/src/adapter/fold.ts` replaces rather than adds.

**3. `tool_call` names the tool, not the command.** The first frame said `name: shell`, `title: shell`,
`rawInput: {cwd: …}`; the actual command appeared in the later update as `rawInput.command`. So the
line a person reads while a tool runs shows the arguments known at that moment and can be updated by the
result line — it is not a promise that the full command was visible at the start.

**4. Cost arrived as money, not as credits.** `usage_update` carried `cost: {amount: 0, currency: USD}`
because the model was a free tier. `Timing.credits` stays `null` for this driver: credits are the
product's own meter, and writing a provider's dollar figure into it would make one number mean two
things depending on which backend answered. `tokens` is mapped (`totalTokens: 10309`), `seconds` is
measured by the sidecar, `credits` is left absent.

**5. Closing stdin was enough.** After the turn the sidecar dropped the write end of the child's stdin
and the process exited `0` on its own **1.5 s** later, with no signal sent. That is the measurement the
stop ladder's patience is sized against: `STOP_GRACE` is `10 s` per rung, a bound on a driver that
ignores the request, not a budget a turn is expected to consume.

**6. Two update kinds carry no frame.** `available_commands_update` and `session_info_update` are real
and frequent; one is a slash-command list this build does not surface, the other is a session title.
They become log lines rather than being dropped silently, so a reader of a capture can tell an unmapped
kind from a lost one.

### The capture

One prompt, authorized by the owner for this row, spent on a free-tier model at a stated cost of `0`.
The working directory is the scratch tree the probe created, written as `<workdir>` because a real
absolute path does not belong in tracked content. Timestamps are seconds from the start of the session.

```text
[0.5s] RESPONSE id=0 {"protocolVersion":1,"agentCapabilities":{"loadSession":true,"mcpCapabilities":
         {"http":true,"sse":false},"promptCapabilities":{"embeddedContext":true,"image":true},
         "sessionCapabilities":{"additionalDirectories":{},"close":{},"delete":{},"fork":{},"list":{},
         "resume":{}},"_meta":{"opencode/child-session-updates":true}},
         "authMethods":[{"description":"Run `opencode auth login` in the terminal",
         "name":"Login with opencode","id":"opencode-login"}],"_meta":{"steering":{"supported":true}},
         "agentInfo":{"name":"OpenCode","version":"2.5.1"}}
[5.4s] RESPONSE id=1 {"sessionId":"ses_…","configOptions":[{"id":"model", … ,"currentValue":
         "opencode/deepseek-v4.1-flash-free"}, {"id":"effort","currentValue":"default"},
         {"id":"mode","currentValue":"build"}]}
[5.4s] NOTIFY session/update {"sessionUpdate":"available_commands_update","availableCommands":[
         init, review, goal, automation, compact, opencode, report, browser, …]}
[7.3s] NOTIFY session/update {"sessionUpdate":"agent_thought_chunk","messageId":"msg_…:reasoning:0",
         "content":{"type":"text","text":"The user wants me to run exactly one `ls` command …"}}
[7.4s] NOTIFY session/update {"sessionUpdate":"agent_thought_chunk", … }
[7.5s] NOTIFY session/update {"sessionUpdate":"agent_thought_chunk", … }
[7.5s] NOTIFY session/update {"sessionUpdate":"tool_call","toolCallId":"call_…","name":"shell",
         "title":"shell","kind":"execute","status":"pending","locations":[{"path":"<workdir>"}],
         "rawInput":{"cwd":"<workdir>"}}
[7.6s] NOTIFY session/update {"sessionUpdate":"session_info_update","title":"Đếm mục bằng ls"}
[7.7s] NOTIFY session/update {"sessionUpdate":"tool_call_update","toolCallId":"call_…",
         "status":"in_progress","kind":"execute","title":"ls","locations":[{"path":"<workdir>"}],
         "rawInput":{"command":"ls","workdir":"<workdir>"}}
[7.8s] NOTIFY session/update { … identical to the previous frame … }
[7.9s] NOTIFY session/update {"sessionUpdate":"tool_call_update","toolCallId":"call_…",
         "status":"completed","content":[{"type":"content","content":{"type":"text",
         "text":"…three entries…"}}],"rawOutput":{"metadata":{"status":"completed","truncated":false,
         "exit":0}}}
[8.9s] NOTIFY session/update {"sessionUpdate":"agent_message_chunk","messageId":"msg_…",
         "content":{"type":"text","text":"Đã chạy `ls` … Có **3** mục: …"}}
[9.1s] NOTIFY session/update {"sessionUpdate":"agent_message_chunk", … }
[9.1s] NOTIFY session/update {"sessionUpdate":"usage_update","used":5197,"size":200000,
         "cost":{"amount":0,"currency":"USD"}}
[9.1s] RESPONSE id=2 {"stopReason":"end_turn","usage":{"inputTokens":4479,"outputTokens":121,
         "totalTokens":10309,"thoughtTokens":77,"cachedReadTokens":5632},"_meta":{}}
[9.1s] turn done — the write end of the child's stdin is dropped
[10.6s] child exit 0
```

Reproducing the handshake alone costs nothing and needs no prompt: start the driver, send `initialize`,
and stop. Reproducing a turn spends quota, which is the owner's call per row.

### The same work-unit driven by the sidecar binary

The capture above makes the wire its subject. This one makes the product its subject: the binary this
repository builds, at commit `41284e1`, with the driver named by `--program` because `PATH` does not carry
it.

```text
cargo build -p runtime --bin felinum-sidecar
target/debug/felinum-sidecar --backend opencode --program <bundle> <workdir>
```

One prompt, authorized by the owner, on the same free-tier model at a stated cost of `0`. The tree held
three entries — `alpha.txt`, `beta.txt`, `gamma/` — which is what makes the answer checkable against the
filesystem rather than against the driver's own confidence. The session id, the working directory and the
bundle path are written as `<session>`, `<workdir>` and `<bundle>`: the first is per-run, the other two are
machine facts.

| When | What the terminal shows |
|---|---|
| 2 s | `ready · OpenCode 2.5.1 · acp/1 · hồ sơ <session> · model=opencode/deepseek-v4.1-flash-free · effort=default · mode=build` |
| 4 s | `· an update this build does not carry: available_commands_update` |
| 4 s | `· title: Đếm mục trong thư mục hiện tại` |
| 4–7 s | six `· reasoning:` entries |
| 7 s | `· đang chạy shell {"cwd":"<workdir>"}` |
| 72 s | `· shell: xong — alpha.txt beta.txt gamma` |
| 72–74 s | the answer, then `· context 5324 of 200000`, then `— xong · 72s · 10571 token` |
| 75 s | `/quit` → `— tạm biệt`; exit code `0`, stderr empty, one second after the input end closed |

The answer closed with `Tổng cộng: **3 mục**.`, the count is right, and the driver ran exactly one `ls`.

**What this second turn changes about the findings above.**

- **Nothing had to be loosened.** Across 27 lines of output there is no `!!` line, no protocol error and no
  refusal. The guards a scripted driver pins held against the real one, and no test was edited to make this
  run pass.
- **Finding 1 reproduced.** No `session/request_permission` arrived for a shell command in either turn, so
  the approval path is still untested against this backend.
- **Finding 3 has a wider edge than the tool line.** The `· đang chạy shell` line quoted
  `{"cwd":"<workdir>"}` while the command itself appeared only in the result line, so echoing `rawInput`
  echoes whatever the driver chose to put there — on this driver, a directory name of this machine. Nothing
  in this repository stores it; it crossed the terminal and no further.
- **A chunk's text carries its own line breaks.** Thirteen of those 27 lines are continuations inside one
  chunk rather than events of their own, so a `· reasoning:` entry can occupy several terminal lines. That is
  the difference between an event and a line: the framed contract keeps one event per line and escapes what
  is inside it, and only the REPL renders the break.
- **`session/new` answered in 2 s here against 5.4 s in the probe capture** — a warm driver, not a different
  protocol. It is recorded because nothing in this build puts a ceiling on the handshake: the sidecar waits
  on the read, so the spread is a fact about the driver and not a margin anybody measured.
- **`used` and `totalTokens` are not the same number** (5324 against 10571), which is the pair finding 4
  keeps apart: context is what the session occupies, tokens is what the turn reported.
- **A driver can attach to a daemon instead of being the whole process tree.** `opencode-cli serve --service`
  was already running three hours and seventeen minutes before this turn, and the turn joined it rather than
  starting it. The ACP child itself was gone one second after the write end of its input closed. Whether a
  detached daemon of this driver is reached by a group stop is **unobserved** — this run did not create one,
  so it cannot answer that, and it is a question for the row that cancels a turn mid-flight.

Reproducing this turn spends a prompt exactly as the first one did.

### What this section does not cover

Login, resume, fork, cancel mid-turn, image prompts, embedded context, MCP-over-ACP, and the effect of
`effort`/`mode` other than reading their current values — this build calls none of them, so this section
says nothing about them. The five other ACP drivers land one section each, with their own row and their
own PR, and each section carries its own capture or says why it has none.
