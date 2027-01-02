import { useEffect, useMemo, useRef, useState } from "react";
import { QUICK_PROMPTS, SLASH_COMMANDS, STAGE_LABELS } from "../data/mock";
import { activeSession, isRunning, useStore } from "../state/store";
import type { ApprovalMode } from "../protocol";
import { Icon } from "./Icon";
import { BTN, GHOST, LABEL, PRIMARY } from "./Ui";

const PERMISSIONS: [ApprovalMode, string, string][] = [
  ["ask", "Hỏi trước", "Mọi chỉnh sửa tệp đều hiện thẻ chờ duyệt."],
  ["auto", "Trong phạm vi", "Tự duyệt trong workspace đang mở."],
  ["full", "Toàn quyền", "Tự động áp dụng mà không hỏi lại."],
];

const PERM_LABEL = Object.fromEntries(PERMISSIONS.map(([mode, label]) => [mode, label])) as Record<
  ApprovalMode,
  string
>;

export function Composer({ target }: { target: "solo" | "team" }) {
  const { state, dispatch } = useStore();
  const [text, setText] = useState("");
  const [acIndex, setAcIndex] = useState(0);
  const [permOpen, setPermOpen] = useState(false);
  const [ctxOpen, setCtxOpen] = useState(false);
  const [attachOpen, setAttachOpen] = useState(false);
  const area = useRef<HTMLTextAreaElement>(null);
  const session = activeSession(state);
  const running = target === "solo" && isRunning(state);

  const workspace = state.workspaces[state.activeWorkspaceId];
  const files = Object.keys(workspace?.files ?? {});

  const acItems = useMemo(() => {
    const token = text.slice(text.lastIndexOf("@"), text.length);
    if (text.endsWith("/") || text.endsWith(" /")) {
      const q = text.split(/\s/).at(-1) ?? "";
      return SLASH_COMMANDS.filter((c) => c.cmd.startsWith(q)).map((c) => ({
        kind: "slash" as const,
        label: c.cmd,
        note: c.desc,
      }));
    }
    if (!token.startsWith("@") || text.endsWith(" ")) {
      return [];
    }
    const q = token.slice(1).toLowerCase();
    return files
      .filter((path) => path.toLowerCase().includes(q))
      .slice(0, 8)
      .map((path) => ({ kind: "file" as const, label: path, note: "đính tệp" }));
  }, [files, text]);

  useEffect(() => {
    const el = area.current;
    if (el === null) {
      return;
    }
    el.style.height = "auto";
    el.style.height = `${Math.min(190, Math.max(54, el.scrollHeight))}px`;
  }, [text]);

  const applyAc = (item: (typeof acItems)[number]) => {
    if (item.kind === "file") {
      dispatch({ type: "chipAdd", path: item.label });
      setText((prev) => prev.replace(/@\S*$/, ""));
    } else {
      setText(`${item.label} `);
      runSlash(item.label);
    }
  };

  const runSlash = (cmd: string) => {
    if (cmd === "/diff") {
      dispatch({ type: "drawer", open: true, tab: "diff" });
    } else if (cmd === "/files") {
      dispatch({ type: "drawer", open: true, tab: "files" });
    } else if (cmd === "/search") {
      dispatch({ type: "explorerMode", mode: "content" });
      dispatch({ type: "drawer", open: true, tab: "files" });
    } else if (cmd === "/mcp") {
      dispatch({ type: "mode", mode: "settings" });
      dispatch({ type: "settingsTab", tab: "mcp" });
    } else if (cmd === "/compact") {
      dispatch({ type: "sessionCompact" });
    } else if (cmd === "/review") {
      setText("Rà soát kỹ diff hiện tại trong .github/workflows/ci.yml và chỉ ra rủi ro nếu có.");
    } else if (cmd === "/recall") {
      dispatch({ type: "palette", open: true });
    }
  };

  const fullPrompt = () => {
    const extras: string[] = [];
    if (state.chips.length > 0) {
      extras.push(`Tệp đính kèm: ${state.chips.map((f) => `\`${f}\``).join(", ")}`);
    }
    if (state.commentRefs.length > 0) {
      extras.push(state.commentRefs.map((c) => c.detail).join("\n"));
    }
    return [text.trim(), ...extras].filter(Boolean).join("\n");
  };

  const send = () => {
    const prompt = fullPrompt();
    if (prompt === "") {
      return;
    }
    if (target === "team") {
      dispatch({ type: "roomSay", text: prompt });
    } else {
      dispatch({ type: "send", prompt });
    }
    setText("");
  };

  const ctxPct = session?.ctxPct ?? 4;
  const circ = 56.5;
  const offset = circ - (circ * Math.min(100, ctxPct)) / 100;
  const local = state.providers.find((p) => p.model === state.activeModel)?.local ?? true;
  const progress = state.frames.length === 0 ? 0 : state.revealed / state.frames.length;
  const stage = STAGE_LABELS[Math.min(STAGE_LABELS.length - 1, Math.floor(progress * STAGE_LABELS.length))];
  const acOpen = acItems.length > 0 && !text.endsWith(" ");

  return (
    <div className="composer-wrap">
      {target === "solo" && state.queued.length > 0 ? (
        <div className="mb-2 space-y-1.5">
          {state.queued.map((item, index) => (
            <div
              key={`${item}-${index}`}
              className="flex items-center gap-2 rounded-xl border border-line bg-surface px-3 py-1.5 text-[12px]"
            >
              <span className="mono rounded bg-surface2 px-1.5 py-0.5 text-[10.5px] text-faint">
                #{index + 1}
              </span>
              <span className="flex-1 truncate text-dim">{item}</span>
              <button
                type="button"
                onClick={() => dispatch({ type: "steerQueued", index })}
                className="text-[11.5px] font-medium text-pending hover:underline"
              >
                Lái hướng ngay
              </button>
              <button
                type="button"
                onClick={() => dispatch({ type: "unqueue", index })}
                className="px-1 text-[13px] text-faint"
              >
                ×
              </button>
            </div>
          ))}
        </div>
      ) : null}

      {acOpen ? (
        <div className="absolute bottom-full left-0 z-40 mb-2 max-h-[260px] w-full max-w-[480px] overflow-y-auto rounded-xl border border-line bg-surface p-1.5 shadow-panel" role="listbox">
          {acItems.map((item, index) => (
            <button
              key={`${item.kind}-${item.label}`}
              type="button"
              onClick={() => applyAc(item)}
              className={`flex w-full items-center justify-between gap-3 rounded-lg px-3 py-1.5 text-left text-[12.5px] ${
                index === acIndex ? "bg-accent-soft text-ink" : "text-dim"
              }`}
            >
              <span className="mono truncate">{item.kind === "slash" ? item.label : `@${item.label}`}</span>
              <span className="flex-none text-[11px] text-faint">{item.note}</span>
            </button>
          ))}
        </div>
      ) : null}

      <div className="composer-shell">
        {state.chips.length > 0 || state.commentRefs.length > 0 ? (
          <div className="mb-2.5 flex flex-wrap gap-1.5">
            {state.chips.map((path) => (
              <span
                key={path}
                className="mono inline-flex items-center gap-1.5 rounded-lg border border-line bg-surface2 px-2 py-0.5 text-[11.5px]"
              >
                <Icon id="i-file" size="xs" className="text-accent" />
                <span className="max-w-[180px] truncate">{path}</span>
                <button
                  type="button"
                  onClick={() => dispatch({ type: "chipRemove", path })}
                  className="hover:text-danger"
                >
                  ×
                </button>
              </span>
            ))}
            {state.commentRefs.map((ref, index) => (
              <span
                key={ref.id}
                className="inline-flex items-center gap-1.5 rounded-lg border border-pending bg-pending/12 px-2 py-0.5 text-[11.5px]"
              >
                <Icon id="i-comment" size="xs" className="text-pending" />
                {ref.summary}
                <button
                  type="button"
                  onClick={() => dispatch({ type: "commentRefRemove", index })}
                  className="hover:text-danger"
                >
                  ×
                </button>
              </span>
            ))}
          </div>
        ) : null}

        <textarea
          ref={area}
          rows={2}
          value={text}
          placeholder={
            target === "solo"
              ? "Nhắn yêu cầu cho felinum… Gõ @ tệp hoặc / lệnh"
              : "Nhắn vào phòng… Gõ @ tệp/agent hoặc / lệnh nhanh"
          }
          onChange={(event) => setText(event.target.value)}
          onKeyDown={(event) => {
            if (acOpen && acItems.length > 0) {
              if (event.key === "ArrowDown") {
                event.preventDefault();
                setAcIndex((i) => (i + 1) % acItems.length);
                return;
              }
              if (event.key === "ArrowUp") {
                event.preventDefault();
                setAcIndex((i) => (i - 1 + acItems.length) % acItems.length);
                return;
              }
              if (event.key === "Enter" || event.key === "Tab") {
                event.preventDefault();
                applyAc(acItems[acIndex] ?? acItems[0]);
                return;
              }
            }
            if (event.key === "Enter" && !event.shiftKey) {
              event.preventDefault();
              send();
            }
          }}
          className="composer-ta"
        />

        <div className="flex flex-wrap items-center gap-2">
          <div className="relative">
            <button
              type="button"
              title="Đính tệp từ workspace"
              onClick={() => setAttachOpen((open) => !open)}
              className={`${GHOST} grid h-8 w-8 place-items-center border`}
            >
              <Icon id="i-paperclip" size="s" />
            </button>
            {attachOpen ? (
              <div className="absolute bottom-full left-0 z-40 mb-2 max-h-[240px] w-64 overflow-y-auto rounded-xl border border-line bg-surface p-1.5 shadow-panel">
                <div className={`px-2 py-1 ${LABEL}`}>Tệp trong workspace</div>
                {files.map((path) => (
                  <button
                    key={path}
                    type="button"
                    onClick={() => {
                      dispatch({ type: "chipAdd", path });
                      setAttachOpen(false);
                    }}
                    className="mono block w-full truncate rounded-lg px-3 py-1.5 text-left text-[12px] text-dim hover:bg-surface2 hover:text-ink"
                  >
                    {path}
                  </button>
                ))}
              </div>
            ) : null}
          </div>

          {target === "solo" ? (
            <div className="relative">
              <button
                type="button"
                onClick={() => setPermOpen((open) => !open)}
                className={`${GHOST} flex h-8 items-center gap-1.5 border px-2.5 text-[12.5px] font-medium text-ink`}
              >
                <Icon id="i-shield" size="xs" className="text-pending" />
                <span>{PERM_LABEL[state.approvalMode]}</span>
                <Icon id="i-chev-d" size="xs" className="text-faint" />
              </button>
              {permOpen ? (
                <div className="absolute bottom-full left-0 z-40 mb-2 w-72 rounded-xl border border-line bg-surface p-1.5 shadow-panel">
                  {PERMISSIONS.map(([mode, label, desc]) => (
                    <button
                      key={mode}
                      type="button"
                      onClick={() => {
                        dispatch({ type: "approvalMode", mode });
                        dispatch({
                          type: "decision",
                          decision: mode === "ask" ? "pending" : "applied",
                        });
                        setPermOpen(false);
                      }}
                      className={`w-full rounded-lg px-3 py-2 text-left ${
                        state.approvalMode === mode ? "bg-accent-soft" : ""
                      }`}
                    >
                      <div className="text-[12.5px] font-semibold">{label}</div>
                      <div className="text-[11.5px] text-dim">{desc}</div>
                    </button>
                  ))}
                </div>
              ) : null}
            </div>
          ) : (
            <span className="mono text-[11.5px] text-pending">
              {state.teamDecision === "pending" && state.activeRoomId === "ci-logs"
                ? "● 1 thẻ chờ duyệt"
                : ""}
            </span>
          )}

          <div className="ml-auto flex items-center gap-2">
            {target === "solo" && running && text.trim() !== "" ? (
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => {
                    dispatch({ type: "queue", text: text.trim() });
                    setText("");
                  }}
                  className={`${GHOST} h-8 border px-2.5 text-[12px] font-medium`}
                >
                  Xếp hàng
                </button>
                <button
                  type="button"
                  onClick={() => {
                    dispatch({ type: "steer", text: text.trim() });
                    setText("");
                  }}
                  className={`${PRIMARY} h-8 bg-pending px-2.5 text-[12px]`}
                >
                  Lái hướng
                </button>
              </div>
            ) : null}

            {target === "solo" ? (
              <div className="relative">
                <button
                  type="button"
                  title="Ngữ cảnh, tốc độ & chi phí"
                  onClick={() => setCtxOpen((open) => !open)}
                  className={`${GHOST} mono flex h-8 items-center gap-1.5 border px-2 text-[11.5px]`}
                >
                  <svg width="18" height="18" viewBox="0 0 24 24">
                    <circle cx="12" cy="12" r="9" fill="none" stroke="var(--color-line2)" strokeWidth="2.6" />
                    <circle
                      cx="12"
                      cy="12"
                      r="9"
                      fill="none"
                      stroke={ctxPct >= 75 ? "var(--color-pending)" : "var(--color-accent)"}
                      strokeWidth="2.6"
                      strokeLinecap="round"
                      strokeDasharray={circ}
                      strokeDashoffset={offset}
                      transform="rotate(-90 12 12)"
                    />
                  </svg>
                  <span>{ctxPct}%</span>
                </button>
                {ctxOpen ? <CtxPop pct={ctxPct} local={local} onClose={() => setCtxOpen(false)} /> : null}
              </div>
            ) : null}

            <button
              type="button"
              aria-label={running ? "Dừng" : "Gửi"}
              onClick={() => {
                if (running) {
                  dispatch({ type: "stop" });
                  return;
                }
                send();
              }}
              className={`${PRIMARY} grid h-8 w-8 place-items-center rounded-full`}
            >
              <Icon id={running ? "i-stop" : "i-up"} size="s" />
            </button>
          </div>
        </div>
      </div>

      {target === "solo" && state.mode === "solo" && (session?.empty ?? false) ? (
        <div className="chat-container mt-3.5 flex flex-wrap justify-center gap-2">
          {QUICK_PROMPTS.map((item) => (
            <button
              key={item.label}
              type="button"
              onClick={() => dispatch({ type: "send", prompt: item.prompt })}
              className={`${BTN} h-auto border px-3 py-1.5 rounded-full text-[12.5px] font-normal`}
            >
              {item.label}
            </button>
          ))}
        </div>
      ) : null}

      {target === "solo" && running ? (
        <div className="mono mt-2 text-center text-[11px] text-faint">{stage}</div>
      ) : null}
    </div>
  );
}

function CtxPop({ pct, local, onClose }: { pct: number; local: boolean; onClose: () => void }) {
  const { dispatch } = useStore();
  const tokUsed = Math.round((pct / 100) * 32_000);
  const estCost = local ? "$0" : `$${((tokUsed / 1_000_000) * 3).toFixed(4)}`;
  return (
    <div className="absolute bottom-full right-0 z-40 mb-2 w-72 rounded-xl border border-line bg-surface p-3.5 text-[12px] shadow-panel">
      <div className="mb-2 flex items-center justify-between">
        <span className="text-[13px] font-semibold">Ngữ cảnh phiên</span>
        <span className={`mono text-[11.5px] ${pct >= 75 ? "text-pending" : "text-dim"}`}>{pct}%</span>
      </div>
      <div className="mb-3 h-1.5 w-full overflow-hidden rounded-full bg-surface3">
        <div
          className={`h-full rounded-full ${pct >= 75 ? "bg-pending" : "bg-accent"}`}
          style={{ width: `${pct}%` }}
        />
      </div>
      <div className="mb-3 grid grid-cols-2 gap-2 text-[11.5px]">
        <Cell label="Tốc độ" value={local ? "42 tok/s" : "68 tok/s"} />
        <Cell label="Token vào / ra" value={`${(tokUsed / 1000).toFixed(1)}k / ${((tokUsed * 0.14) / 1000).toFixed(1)}k`} />
        <Cell label="Thời gian chạy" value={pct > 10 ? "18,4 giây" : "0,0 giây"} />
        <Cell label="Chi phí ước tính" value={estCost} tone={local ? "text-ok" : "text-ink"} />
      </div>
      {pct >= 75 ? (
        <div className="mb-2 rounded-lg bg-pending/12 px-2 py-1.5 text-[11.5px] text-pending">
          Ngữ cảnh cao · nên nén phiên mới
        </div>
      ) : null}
      <button
        type="button"
        onClick={() => {
          onClose();
          dispatch({ type: "sessionCompact" });
        }}
        className={`${GHOST} h-8 w-full border text-[12px] font-medium ${pct >= 75 ? "border-pending" : ""}`}
      >
        Tóm tắt sang phiên mới
      </button>
    </div>
  );
}

function Cell({ label, value, tone = "text-ink" }: { label: string; value: string; tone?: string }) {
  return (
    <div className="rounded-lg border border-line bg-surface2 p-2">
      <div className="text-faint">{label}</div>
      <div className={`mono mt-0.5 font-medium ${tone}`}>{value}</div>
    </div>
  );
}
