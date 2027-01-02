import { SCHEMA_VERSION, type Event, type Frame } from "../protocol";
import { CI_DIFF_LINES } from "../data/mock";

// The sidecar writes one `Frame<Event>` per NDJSON line. Until the wire is connected this module is the
// only producer, and it produces the type the wire carries, so the panes already read contract shapes
// instead of a UI invention the next row would have to restate.
export type WireFrame = Frame<Event>;

const frame = <E extends Event>(event: E): Frame<E> => ({ v: SCHEMA_VERSION, ...event });

export const CI_TURN_ID = "t-ci-1";

export type PatchCall = {
  callId: string;
  path: string;
  lines: string[];
  cardId: string;
  lease: string;
  jail: string;
  egress: string;
};

// The turn that produced the `.github/workflows/ci.yml` patch, as the frames that wrote it.
export function ciTurn(): WireFrame[] {
  const turn = CI_TURN_ID;
  const frames: WireFrame[] = [
    frame({
      type: "stream_open",
      schema_version: SCHEMA_VERSION,
      workspace: "felinum",
      backend: "llama.cpp",
    }),
    frame({ type: "turn_started", turn_id: turn }),
    call(turn, "c1", "read_file", { path: ".github/workflows/ci.yml", lines: "72-79" }),
    result(turn, "c1", "read_file", "completed", "8 dòng, khối upload-artifact"),
    call(turn, "c2", "search", { query: "xtask/out", path: "xtask/src" }),
    result(turn, "c2", "search", "completed", "1 lần khớp ở xtask/src/gate.rs"),
    call(turn, "c3", "measure", { path: "xtask/out" }),
    result(turn, "c3", "measure", "completed", "588 MB · 18 tệp .log = 36.8 KB"),
    frame({
      type: "tool_call",
      turn_id: turn,
      call_id: "c4",
      tool: "edit_file",
      args: {
        card_id: "card-ci-1",
        lease: "lease-ci-1",
        path: ".github/workflows/ci.yml",
        jail: "workspace jail",
        egress: "local-only",
        patch: CI_DIFF_LINES.map((line) => `${line.k}${line.t}`),
      },
    }),
    frame({
      type: "log",
      turn_id: turn,
      level: "warn",
      message: "edit_file chờ duyệt: card-ci-1 giữ write lease của .github/workflows/ci.yml",
    }),
  ];
  for (const text of [
    "Đã thu gọn đường dẫn artifact trong ",
    "`.github/workflows/ci.yml`",
    " từ `xtask/out/` thành `xtask/out/verify-*/*.log`, giảm dung lượng tải lên từ **~588 MB** xuống khoảng **~37 KB**.",
  ]) {
    frames.push(frame({ type: "text_delta", turn_id: turn, text }));
  }
  frames.push(
    frame({
      type: "turn_finished",
      turn_id: turn,
      outcome: "completed",
      timing: { seconds: 41, tokens: 2_600, credits: null },
    }),
  );
  frames.push(frame({ type: "stream_closed", outcome: "completed" }));
  return frames;
}

// A blank turn for a prompt the mock has no script for: the stream opens, says it is thinking, and
// closes. Everything the panes render still arrives as a frame.
export function echoTurn(prompt: string): WireFrame[] {
  const turn = `t-${Math.floor(performance.now()).toString(36)}`;
  return [
    frame({
      type: "stream_open",
      schema_version: SCHEMA_VERSION,
      workspace: "felinum",
      backend: "llama.cpp",
    }),
    frame({ type: "turn_started", turn_id: turn }),
    frame({
      type: "log",
      turn_id: turn,
      level: "info",
      message: "mock adapter: chưa có script cho yêu cầu này, trả lời khung",
    }),
    frame({
      type: "text_delta",
      turn_id: turn,
      text: `(mock) Nhận yêu cầu: ${prompt}\n\nBản clone này chưa nối sidecar — câu trả lời sẽ tới từ NDJSON khi wire thật chạy.`,
    }),
    frame({
      type: "turn_finished",
      turn_id: turn,
      outcome: "completed",
      // Reported as nothing measured on purpose: a local run answers in seconds at best, and the
      // pane has to render that state too.
      timing: { seconds: null, tokens: null, credits: null },
    }),
    frame({ type: "stream_closed", outcome: "completed" }),
  ];
}

function call(
  turnId: string,
  callId: string,
  tool: string,
  args: Record<string, string | string[]>,
): WireFrame {
  return frame({ type: "tool_call", turn_id: turnId, call_id: callId, tool, args });
}

function result(
  turnId: string,
  callId: string,
  tool: string,
  status: "completed" | "failed" | "interrupted",
  summary: string,
): WireFrame {
  return frame({ type: "tool_result", turn_id: turnId, call_id: callId, tool, status, summary });
}

// The patch carried by an edit call, read back out of the wire shape so the diff card is derived from
// the frame rather than from a separate UI fixture.
export function patchOf(event: Event): PatchCall | null {
  if (event.type !== "tool_call" || event.tool !== "edit_file") {
    return null;
  }
  const args = event.args as Record<string, unknown>;
  if (typeof args.path !== "string" || !Array.isArray(args.patch)) {
    return null;
  }
  const text = (value: unknown, fallback: string) =>
    typeof value === "string" ? value : fallback;
  return {
    callId: event.call_id,
    path: args.path,
    lines: args.patch.filter((line): line is string => typeof line === "string"),
    cardId: text(args.card_id, "card-?"),
    lease: text(args.lease, "lease-?"),
    jail: text(args.jail, "workspace jail"),
    egress: text(args.egress, "local-only"),
  };
}
