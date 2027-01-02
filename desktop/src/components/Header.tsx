import { useEffect, useRef, useState } from "react";
import { activeSession, useStore } from "../state/store";
import { Icon } from "./Icon";
import { GHOST } from "./Ui";

export function Header({ onToggleMobile }: { onToggleMobile: () => void }) {
  const { state, dispatch } = useStore();
  const [menu, setMenu] = useState(false);
  const modelWrap = useRef<HTMLDivElement>(null);
  const session = activeSession(state);
  const room = state.rooms[state.activeRoomId];

  const badge =
    state.mode === "solo"
      ? { text: "SOLO", tone: "text-native" }
      : state.mode === "team"
        ? { text: "TEAM", tone: "text-opencode" }
        : { text: "CÀI ĐẶT", tone: "text-dim" };
  const title =
    state.mode === "solo"
      ? (session?.title ?? "Phiên mới")
      : state.mode === "team"
        ? (room?.name ?? "#ci-logs")
        : "Cấu hình hệ thống";

  useEffect(() => {
    if (!menu) {
      return;
    }
    const onDown = (event: MouseEvent) => {
      if (!modelWrap.current?.contains(event.target as Node)) {
        setMenu(false);
      }
    };
    window.addEventListener("mousedown", onDown);
    return () => window.removeEventListener("mousedown", onDown);
  }, [menu]);

  return (
    <header className="flex h-12 flex-none items-center gap-2.5 border-b border-line bg-surface px-4">
      <button
        type="button"
        aria-label="Mở thanh bên"
        onClick={onToggleMobile}
        className={`${GHOST} grid h-8 w-8 place-items-center border lg:hidden`}
      >
        <Icon id="i-menu" size="s" />
      </button>

      <div className="flex min-w-0 items-center gap-2">
        <span
          className={`mono flex-none rounded-md border border-line bg-surface2 px-2 py-0.5 text-[11px] font-semibold ${badge.tone}`}
        >
          {badge.text}
        </span>
        <h1 className="truncate text-[14px] font-semibold">{title}</h1>
      </div>

      <div className="ml-auto flex items-center gap-2">
        <div className="relative" ref={modelWrap}>
          <button
            type="button"
            onClick={() => setMenu((open) => !open)}
            className={`${GHOST} flex h-8 items-center gap-2 border px-2.5 text-[12px]`}
          >
            <span className="h-1.5 w-1.5 flex-none rounded-full bg-ok" />
            <span className="mono max-w-[170px] truncate text-ink">{state.activeModel}</span>
            <Icon id="i-chev-d" size="xs" />
          </button>
          {menu ? (
            <div className="absolute right-0 z-40 mt-1.5 w-72 rounded-xl border border-line bg-surface p-1.5 shadow-panel">
              {state.providers.map((provider) => {
                const active = provider.model === state.activeModel;
                return (
                  <button
                    key={provider.name}
                    type="button"
                    onClick={() => {
                      dispatch({ type: "model", model: provider.model });
                      setMenu(false);
                    }}
                    className={`flex w-full items-center justify-between rounded-lg px-3 py-2 text-left text-[12.5px] ${
                      active ? "bg-accent-soft" : ""
                    }`}
                  >
                    <span className="mono truncate text-ink">{provider.model}</span>
                    <span
                      className={`ml-2 flex-none text-[11px] ${
                        provider.price.includes("free") ? "text-ok" : "text-faint"
                      }`}
                    >
                      {provider.price}
                    </span>
                  </button>
                );
              })}
            </div>
          ) : null}
        </div>

        <button
          type="button"
          title="Phát lại / đặt lại khung xem"
          aria-label="Phát lại"
          onClick={() => {
            if (state.mode === "team") {
              dispatch({ type: "replay" });
              return;
            }
            dispatch({ type: "session", id: "s-ci" });
            dispatch({ type: "decision", decision: "pending" });
          }}
          className={`${GHOST} grid h-8 w-8 place-items-center border`}
        >
          <Icon id="i-reset" size="s" />
        </button>

        <button
          type="button"
          title="Mở Tệp & Diff (Ctrl+E)"
          onClick={() => dispatch({ type: "drawer", open: !state.drawerOpen, tab: "files" })}
          className={`${GHOST} flex h-8 items-center gap-1.5 border px-2.5 text-[12.5px] font-medium text-ink`}
        >
          <Icon id="i-panel" size="s" />
          <span className="hidden sm:inline">Tệp & Diff</span>
          <kbd className="mono hidden rounded border border-line px-1 text-[10px] text-faint lg:inline">
            Ctrl+E
          </kbd>
        </button>

        <button
          type="button"
          title="Bảng lệnh (Ctrl+K)"
          onClick={() => dispatch({ type: "palette", open: true })}
          className={`${GHOST} flex h-8 items-center gap-1.5 border px-2.5 text-[12px]`}
        >
          <Icon id="i-search" size="s" />
          <kbd className="mono hidden text-[10.5px] md:inline">Ctrl+K</kbd>
        </button>

        <button
          type="button"
          title="Đổi giao diện tối/sáng"
          aria-label="Đổi giao diện"
          onClick={() => dispatch({ type: "theme", theme: state.theme === "dark" ? "light" : "dark" })}
          className={`${GHOST} grid h-8 w-8 place-items-center border`}
        >
          <Icon id={state.theme === "dark" ? "i-moon" : "i-sun"} size="s" />
        </button>
      </div>
    </header>
  );
}
