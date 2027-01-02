import { createContext, useContext, useEffect, useMemo, useState } from "react";
import type { ReactNode } from "react";
import { Icon } from "./Icon";
import { useStore } from "../state/store";
import type { Mode } from "../state/store";

type Modal = { body: ReactNode; width: string };

const ModalContext = createContext<{
  modal: Modal | null;
  open: (body: ReactNode, width?: string) => void;
  close: () => void;
}>({ modal: null, open: () => {}, close: () => {} });

export function useModal() {
  return useContext(ModalContext);
}

export function ModalProvider({ children }: { children: ReactNode }) {
  const [modal, setModal] = useState<Modal | null>(null);
  const value = useMemo(
    () => ({
      modal,
      open: (body: ReactNode, width = "460px") => setModal({ body, width }),
      close: () => setModal(null),
    }),
    [modal],
  );
  return <ModalContext.Provider value={value}>{children}</ModalContext.Provider>;
}

export function ModalHost() {
  const { modal, close } = useModal();
  useEffect(() => {
    if (modal === null) {
      return;
    }
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        close();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [modal, close]);
  if (modal === null) {
    return null;
  }
  return (
    <div
      className="overlay z-[55]"
      onClick={(event) => {
        if (event.target === event.currentTarget) {
          close();
        }
      }}
    >
      <div
        className="w-full rounded-2xl border border-line bg-surface p-5 shadow-panel"
        style={{ maxWidth: modal.width }}
      >
        {modal.body}
      </div>
    </div>
  );
}

export function ModalActions({ children }: { children: ReactNode }) {
  return <div className="mt-4 flex justify-end gap-2">{children}</div>;
}

export function Toast() {
  const { state, dispatch } = useStore();
  useEffect(() => {
    if (state.toast === null) {
      return;
    }
    const timer = window.setTimeout(() => dispatch({ type: "toast", message: null }), 2400);
    return () => window.clearTimeout(timer);
  }, [state.toast, dispatch]);
  if (state.toast === null) {
    return null;
  }
  return (
    <div className="pointer-events-none fixed bottom-5 left-1/2 z-[60] -translate-x-1/2 rounded-xl border border-line2 bg-surface2 px-3.5 py-2 text-[13px] text-ink shadow-panel">
      {state.toast}
    </div>
  );
}

type Command = { label: string; group: string; run: () => void };

export function Palette() {
  const { state, dispatch } = useStore();
  const [query, setQuery] = useState("");
  const [index, setIndex] = useState(0);

  const commands = useMemo<Command[]>(() => {
    const go = (mode: Mode) => () => dispatch({ type: "mode", mode });
    const workspace = state.workspaces[state.activeWorkspaceId];
    return [
      {
        label: "Mở Tệp & Diff (Tệp)",
        group: "Tệp & Diff",
        run: () => dispatch({ type: "drawer", open: true, tab: "files" }),
      },
      {
        label: "Tìm nội dung workspace (Ctrl+Shift+F)",
        group: "Tệp & Diff",
        run: () => {
          dispatch({ type: "explorerMode", mode: "content" });
          dispatch({ type: "drawer", open: true, tab: "files" });
        },
      },
      {
        label: "Mở Diff 1 cột / 2 cột",
        group: "Tệp & Diff",
        run: () =>
          dispatch({
            type: "diffLayout",
            layout: state.diffLayout === "split" ? "unified" : "split",
          }),
      },
      { label: "Tóm tắt ngữ cảnh (/compact)", group: "Solo", run: () => dispatch({ type: "sessionCompact" }) },
      { label: "Chuyển sang Solo", group: "Điều hướng", run: go("solo") },
      { label: "Chuyển sang Team", group: "Điều hướng", run: go("team") },
      {
        label: "Mở Cài đặt → MCP",
        group: "Cài đặt",
        run: () => {
          dispatch({ type: "mode", mode: "settings" });
          dispatch({ type: "settingsTab", tab: "mcp" });
        },
      },
      {
        label: "Đổi giao diện tối / sáng",
        group: "Giao diện",
        run: () => dispatch({ type: "theme", theme: state.theme === "dark" ? "light" : "dark" }),
      },
      ...Object.keys(workspace?.files ?? {}).map((path) => ({
        label: path,
        group: `Tệp · ${workspace?.name ?? ""}`,
        run: () => dispatch({ type: "openFile", path }),
      })),
    ];
  }, [dispatch, state.activeWorkspaceId, state.diffLayout, state.theme, state.workspaces]);

  const hits = useMemo(() => {
    const q = query.trim().toLowerCase();
    return commands.filter((c) => c.label.toLowerCase().includes(q) || c.group.toLowerCase().includes(q));
  }, [commands, query]);

  if (!state.paletteOpen) {
    return null;
  }
  const picked = hits[Math.min(index, Math.max(0, hits.length - 1))];

  return (
    <div
      className="overlay z-50 items-start pt-[12vh]"
      onClick={(event) => {
        if (event.target === event.currentTarget) {
          dispatch({ type: "palette", open: false });
        }
      }}
    >
      <div className="w-full max-w-[540px] overflow-hidden rounded-2xl border border-line bg-surface shadow-panel">
        <div className="flex h-12 items-center gap-2.5 border-b border-line px-4">
          <Icon id="i-search" size="s" className="text-faint" />
          <input
            autoFocus
            value={query}
            onChange={(event) => {
              setQuery(event.target.value);
              setIndex(0);
            }}
            onKeyDown={(event) => {
              if (event.key === "ArrowDown") {
                event.preventDefault();
                setIndex((i) => (hits.length === 0 ? 0 : (i + 1) % hits.length));
              } else if (event.key === "ArrowUp") {
                event.preventDefault();
                setIndex((i) => (hits.length === 0 ? 0 : (i - 1 + hits.length) % hits.length));
              } else if (event.key === "Enter" && picked !== undefined) {
                event.preventDefault();
                dispatch({ type: "palette", open: false });
                picked.run();
              }
            }}
            placeholder="Gõ lệnh, tệp, phòng hoặc tìm kiếm…"
            className="min-w-0 flex-1 bg-transparent text-[14px] text-ink outline-none"
          />
          <kbd className="mono rounded border border-line bg-surface2 px-1.5 py-0.5 text-[10.5px] text-faint">
            Esc
          </kbd>
        </div>
        <div className="max-h-[340px] overflow-y-auto p-1.5">
          {hits.length === 0 ? (
            <div className="p-4 text-center text-[13px] text-faint">Không tìm thấy kết quả.</div>
          ) : (
            hits.map((command, i) => (
              <button
                key={`${command.group}-${command.label}`}
                type="button"
                onClick={() => {
                  dispatch({ type: "palette", open: false });
                  command.run();
                }}
                className={`flex w-full items-center justify-between rounded-lg px-3 py-2 text-left text-[13px] ${
                  i === index ? "bg-accent-soft text-ink" : "text-dim"
                }`}
              >
                <span className="truncate">{command.label}</span>
                <span className="ml-3 flex-none text-[11px] text-faint">{command.group}</span>
              </button>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
