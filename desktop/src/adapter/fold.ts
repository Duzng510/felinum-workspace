import type { Event, LogLevel, Outcome, Timing, ToolStatus } from "../protocol";
import { patchOf, type PatchCall, type WireFrame } from "./mock";

export type Step = {
  callId: string;
  tool: string;
  args: string;
  status: ToolStatus | null;
  summary: string;
};

export type Block =
  | { kind: "steps"; steps: Step[] }
  | { kind: "patch"; patch: PatchCall }
  | { kind: "log"; level: LogLevel; message: string }
  | { kind: "text"; text: string }
  | { kind: "finished"; outcome: Outcome; timing: Timing | null };

// Fold the NDJSON frames of one turn into renderable blocks. Nothing here knows about the UI: a frame
// that arrives later simply extends the block list, which is what the live wire will do.
export function foldTurn(frames: WireFrame[]): Block[] {
  const blocks: Block[] = [];
  let pending: Step[] = [];

  const flushSteps = () => {
    if (pending.length > 0) {
      blocks.push({ kind: "steps", steps: pending });
      pending = [];
    }
  };

  for (const wire of frames) {
    const event: Event = wire;
    switch (event.type) {
      case "stream_open":
        break;
      case "turn_started":
        break;
      case "tool_call": {
        const patch = patchOf(event);
        if (patch === null) {
          pending.push({
            callId: event.call_id,
            tool: event.tool,
            args: summarizeArgs(event.args),
            status: null,
            summary: "",
          });
          break;
        }
        flushSteps();
        blocks.push({ kind: "patch", patch });
        break;
      }
      case "tool_result": {
        const step = pending.find((s) => s.callId === event.call_id);
        if (step === undefined) {
          blocks.push({ kind: "log", level: "warn", message: `Kết quả lạ cho ${event.tool}` });
          break;
        }
        step.status = event.status;
        step.summary = event.summary;
        if (pending.every((s) => s.status !== null)) {
          flushSteps();
        }
        break;
      }
      case "log":
        flushSteps();
        blocks.push({ kind: "log", level: event.level, message: event.message });
        break;
      case "text_delta": {
        const last = blocks.at(-1);
        if (last !== undefined && last.kind === "text") {
          last.text += event.text;
        } else {
          flushSteps();
          blocks.push({ kind: "text", text: event.text });
        }
        break;
      }
      case "turn_finished":
        flushSteps();
        blocks.push({ kind: "finished", outcome: event.outcome, timing: event.timing });
        break;
      case "stream_closed": {
        flushSteps();
        // A stream that closes with no turn end never got one: the backend died or refused before
        // `turn_finished`. Saying so is the only thing this frame can render, and it must not read as
        // a second end of turn on a stream that already reported one. It reports no cost either, so
        // the line carries the outcome alone.
        if (!blocks.some((block) => block.kind === "finished")) {
          blocks.push({ kind: "finished", outcome: event.outcome, timing: null });
        }
        break;
      }
    }
  }
  flushSteps();
  return blocks;
}

/// Whether the stream still expects frames: `stream_closed` is what ends a turn on the wire.
export function isRunning(frames: WireFrame[]): boolean {
  return frames.length > 0 && !frames.some((wire) => (wire as Event).type === "stream_closed");
}

function summarizeArgs(args: unknown): string {
  if (typeof args !== "object" || args === null) {
    return "";
  }
  return Object.entries(args as Record<string, unknown>)
    .filter(([key]) => key !== "patch")
    .map(([key, value]) => `${key}: ${typeof value === "string" ? value : JSON.stringify(value)}`)
    .join(" · ");
}

/// The one-line header on the collapsed tool accordion, derived from the calls themselves.
export function stepsHeading(steps: Step[]): string {
  const count = (tool: string) => steps.filter((s) => s.tool === tool).length;
  const parts: string[] = [];
  const named: [string, string][] = [
    ["read_file", "đọc %n tệp"],
    ["search", "tìm %n lần"],
    ["measure", "đo %n lệnh"],
  ];
  let accounted = 0;
  for (const [tool, label] of named) {
    const n = count(tool);
    accounted += n;
    if (n > 0) {
      parts.push(label.replace("%n", String(n)));
    }
  }
  if (steps.length - accounted > 0) {
    parts.push(`gọi ${steps.length - accounted} lệnh`);
  }
  return `Đã ${parts.join(" · ")}`;
}

/// The cost line of a finished turn, in the units the wire counts in. A backend that reported nothing
/// gets an empty string rather than a row of zeroes, and `null` is a stream that never reached a turn
/// end at all.
export function timingLine(timing: Timing | null): string {
  if (timing === null) {
    return "";
  }
  const parts: string[] = [];
  if (timing.seconds !== null) {
    parts.push(`${timing.seconds}s`);
  }
  if (timing.tokens !== null) {
    parts.push(`${timing.tokens} token`);
  }
  if (timing.credits !== null) {
    parts.push(`${timing.credits} credit`);
  }
  return parts.join(" · ");
}
