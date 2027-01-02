import { useState } from "react";
import { foldTurn, isRunning, stepsHeading, timingLine } from "../adapter/fold";
import type { Block, Step } from "../adapter/fold";
import type { PatchCall } from "../adapter/mock";
import { STAGE_LABELS } from "../data/mock";
import type { DiffLine, PatchState } from "../data/mock";
import { activeSession, useStore } from "../state/store";
import { Composer } from "./Composer";
import { Hl, RichText, langOf } from "./Code";
import type { Lang } from "./Code";
import { Icon } from "./Icon";
import { BTN, CARD, PRIMARY, copyText } from "./Ui";

export function SoloPane() {
  const { state, dispatch } = useStore();
  const session = activeSession(state);
  const shown = state.frames.slice(0, state.revealed);
  const running = isRunning(shown);
  const isEmpty = session === undefined || (session.empty && shown.length === 0 && !running);
  const progress = state.frames.length === 0 ? 0 : state.revealed / state.frames.length;
  const stage = Math.min(STAGE_LABELS.length - 1, Math.floor(progress * STAGE_LABELS.length));
  const blocks = foldTurn(shown);

  return (
    <section className={`stage-flex ${isEmpty ? "is-centered" : ""}`} style={{ background: "var(--color-bg)" }}>
      <div className="spacer-top" />
      {isEmpty ? (
        <div className="reveal px-5 pb-5 text-center">
          <div className="chat-container">
            <div className="mb-3 inline-flex items-center gap-2 rounded-full border border-line bg-surface px-3 py-1 text-[12px] text-dim">
              <span className="h-1.5 w-1.5 rounded-full bg-native" />
              <span className="mono">{state.activeWorkspaceId}</span>
              <span>· workspace jail sẵn sàng</span>
            </div>
            <h2 className="mb-1.5 text-[24px] font-semibold tracking-tight">
              Bạn muốn xử lý gì hôm nay?
            </h2>
            <p className="text-[14px] text-dim">
              Gõ <span className="mono rounded bg-surface px-1">@</span> đính tệp,{" "}
              <span className="mono rounded bg-surface px-1">/</span> mở lệnh nhanh, hoặc duyệt code
              tại{" "}
              <button
                type="button"
                className="text-accent underline decoration-dotted"
                onClick={() => dispatch({ type: "drawer", open: true, tab: "files" })}
              >
                Tệp &amp; Diff
              </button>
              .
            </p>
          </div>
        </div>
      ) : (
        <div className="min-h-0 flex-1 overflow-y-auto px-5 py-6">
          <div className="chat-container chat-body space-y-5">
            {(session?.msgs ?? []).map((msg, index) =>
              msg.who === "user" ? (
                <div key={index} className="reveal flex justify-end">
                  <div className="max-w-[82%] whitespace-pre-wrap rounded-2xl border border-line bg-surface2 px-4 py-2.5">
                    <RichText
                      text={msg.text}
                      onOpenFile={(path) => dispatch({ type: "openFile", path })}
                    />
                  </div>
                </div>
              ) : (
                <div key={index} className="reveal whitespace-pre-wrap text-ink">
                  <RichText
                    text={msg.text}
                    onOpenFile={(path) => dispatch({ type: "openFile", path })}
                  />
                </div>
              ),
            )}
            {blocks.map((block, index) => (
              <BlockView
                key={`${block.kind}-${index}`}
                block={block}
                patchState={session?.patch ?? null}
                last={index === blocks.length - 1}
                running={running}
              />
            ))}
            {running ? (
              <div className="reveal space-y-2 rounded-xl border border-line bg-surface px-4 py-3">
                <div className="flex items-center gap-2.5 text-[13.5px]">
                  <span className="h-2 w-2 rounded-full bg-accent" />
                  <span className="shimmer font-medium">{STAGE_LABELS[stage]}</span>
                  <span className="mono ml-auto text-[11px] text-faint">
                    bước {stage + 1}/{STAGE_LABELS.length}
                  </span>
                </div>
                {state.steers.map((steer, index) => (
                  <div
                    key={index}
                    className="mr-1.5 inline-flex items-center gap-1.5 rounded-lg border border-pending bg-pending-soft px-2.5 py-1 text-[12px] text-ink"
                  >
                    <strong>Lái hướng:</strong> {steer}
                  </div>
                ))}
              </div>
            ) : null}
          </div>
        </div>
      )}
      <Composer target="solo" />
      <div className="spacer-bottom" />
    </section>
  );
}

function BlockView({
  block,
  patchState,
  running,
  last,
}: {
  block: Block;
  patchState: PatchState | null;
  running: boolean;
  last: boolean;
}) {
  switch (block.kind) {
    case "steps":
      return <StepsBlock steps={block.steps} />;
    case "patch":
      return <PatchCard patch={block.patch} state={patchState} />;
    case "log":
      return (
        <div
          className={`mono flex items-start gap-2 text-[12px] ${
            block.level === "error"
              ? "text-danger"
              : block.level === "warn"
                ? "text-pending"
                : "text-dim"
          }`}
        >
          <Icon id={block.level === "info" ? "i-chat" : "i-shield"} size="xs" className="mt-0.5" />
          <span>{block.message}</span>
        </div>
      );
    case "text":
      return (
        <p className="reveal text-ink">
          <RichText text={block.text} />
        </p>
      );
    case "finished": {
      if (running && last) {
        return null;
      }
      const cost = timingLine(block.timing);
      return (
        <div className="mono text-[11px] text-faint">
          lượt kết thúc · {block.outcome}
          {cost === "" ? "" : ` · ${cost}`}
        </div>
      );
    }
  }
}

function StepsBlock({ steps }: { steps: Step[] }) {
  const [open, setOpen] = useState(false);
  const done = steps.every((step) => step.status !== null);
  return (
    <div className={`${CARD} overflow-hidden`}>
      <button
        type="button"
        onClick={() => setOpen(!open)}
        className="flex w-full items-center gap-2 px-3.5 py-2 text-[12.5px] text-dim"
      >
        <Icon id="i-chev" size="xs" className={`transition-transform ${open ? "rotate-90" : ""}`} />
        <span>{stepsHeading(steps)}</span>
        <span className={`mono ml-auto text-[11px] ${done ? "text-ok" : "text-pending"}`}>
          {done ? "xong" : "đang chạy"}
        </span>
      </button>
      <div className={`acc-grid ${open ? "is-open" : ""}`} inert={!open}>
        <div className="acc-inner">
          <div className="mono space-y-1 border-t border-line px-3.5 py-2.5 text-[12px] text-dim">
            {steps.map((step) => (
              <div key={step.callId}>
                <span className="text-native">{step.tool}</span> {step.args}
                {step.summary === "" ? null : <span className="text-faint"> — {step.summary}</span>}
              </div>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}

function PatchCard({ patch, state }: { patch: PatchCall; state: PatchState | null }) {
  const { dispatch } = useStore();
  const [open, setOpen] = useState(false);
  const [tech, setTech] = useState(false);
  const pending = state === "pending";
  const applied = state === "applied";
  const expanded = open || pending;
  const lang: Lang = langOf(patch.path);
  const lines: DiffLine[] = patch.lines.map((raw, index) => ({
    n: 76 + index,
    k: raw.startsWith("+") ? "+" : raw.startsWith("-") ? "-" : " ",
    t: raw.slice(1),
  }));
  const added = lines.filter((line) => line.k === "+").length;
  const removed = lines.filter((line) => line.k === "-").length;
  const label = applied ? "✓ Đã sửa" : pending ? "Chờ duyệt sửa" : "Đã từ chối sửa";
  const tone = applied ? "text-ok" : pending ? "text-pending" : "text-danger";

  return (
    <div className={`${CARD} overflow-hidden ${pending ? "card-pending-bar" : ""}`}>
      <div className="flex flex-wrap items-center gap-2.5 px-3.5 py-2.5">
        <button
          type="button"
          onClick={() => setOpen(!open)}
          className="flex min-w-0 flex-1 items-center gap-2 text-left text-[13px] font-medium"
        >
          <Icon id="i-chev" size="xs" className={`transition-transform ${expanded ? "rotate-90" : ""}`} />
          <span className={tone}>{label}</span>
          <span className="mono truncate">{patch.path}</span>
          <span className="mono flex-none rounded-full bg-surface2 px-2 py-0.5 text-[11px] text-dim">
            <span className="text-ok">+{added}</span> <span className="text-danger">−{removed}</span>
          </span>
        </button>
        <button
          type="button"
          className={`${BTN} h-7 px-2.5`}
          onClick={() => {
            dispatch({ type: "openFile", path: patch.path });
            dispatch({ type: "drawer", open: true, tab: "diff" });
          }}
        >
          Mở ở Diff
        </button>
      </div>

      <div className={`acc-grid ${expanded ? "is-open" : ""}`} inert={!expanded}>
        <div className="acc-inner">
          <div className="mono overflow-x-auto border-t border-line bg-surface2 py-1.5">
            {lines.map((line, index) => (
              <DiffRow key={index} line={line} lang={lang} />
            ))}
          </div>

          <div className={`acc-grid ${tech ? "is-open" : ""}`} inert={!tech}>
            <div className="acc-inner">
              <div className="mono grid gap-1.5 border-t border-line bg-bg px-3.5 py-2.5 text-[11.5px] text-dim sm:grid-cols-2">
                <div>card_id: {patch.cardId}</div>
                <div>lease: {patch.lease}</div>
                <div>jail: {patch.jail}</div>
                <div>egress: {patch.egress}</div>
              </div>
            </div>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-3 border-t border-line px-3.5 py-2">
            <div className="flex items-center gap-2">
              <button
                type="button"
                className="text-[12px] font-medium text-dim"
                onClick={() => setTech(!tech)}
              >
                Chi tiết kỹ thuật {tech ? "▴" : "▾"}
              </button>
              <button
                type="button"
                className={`${BTN} h-7 px-2`}
                onClick={async () => {
                  const ok = await copyText(patch.lines.join("\n"));
                  dispatch({
                    type: "toast",
                    message: ok ? "Đã sao chép patch." : "Trình duyệt chặn clipboard.",
                  });
                }}
              >
                Copy patch
              </button>
            </div>
            {pending ? (
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  className="h-7 rounded-lg border border-line px-3 text-[12px] font-medium text-dim"
                  onClick={() => {
                    dispatch({ type: "decision", decision: "denied" });
                    setOpen(false);
                  }}
                >
                  Từ chối
                </button>
                <button
                  type="button"
                  className={`${PRIMARY} h-7 px-3.5 text-[12px] text-white`}
                  onClick={() => {
                    dispatch({ type: "decision", decision: "applied" });
                    setOpen(false);
                  }}
                >
                  Cho phép
                </button>
              </div>
            ) : (
              <span className={`mono text-[11.5px] ${applied ? "text-ok" : "text-danger"}`}>
                {applied ? "ck-2 đã ghi nhận" : "đã hủy bản vá"}
              </span>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

export function DiffRow({ line, lang }: { line: DiffLine; lang: Lang }) {
  return (
    <div className={`cline ${line.k === "+" ? "add" : line.k === "-" ? "del" : ""}`}>
      <span className="cln">{line.n}</span>
      <span className="csym">{line.k === " " ? "" : line.k}</span>
      <span>
        <Hl src={line.t} lang={lang} />
      </span>
    </div>
  );
}
