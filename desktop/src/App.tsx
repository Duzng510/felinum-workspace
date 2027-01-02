import { useEffect, useState } from "react";
import { Drawer } from "./components/Drawer";
import { Header } from "./components/Header";
import { Sprite } from "./components/Icon";
import { ModalHost, Palette, Toast } from "./components/Overlays";
import { SettingsPane } from "./components/SettingsPane";
import { Sidebar } from "./components/Sidebar";
import { SoloPane } from "./components/SoloPane";
import { TeamPane } from "./components/TeamPane";
import { BTN, PRIMARY } from "./components/Ui";
import { isRunning, useStore } from "./state/store";

const REVEAL_MS = 240;

export function App() {
  const { state, dispatch } = useStore();
  const [navOpen, setNavOpen] = useState(false);
  const running = isRunning(state);

  useEffect(() => {
    document.documentElement.dataset.theme = state.theme;
  }, [state.theme]);

  useEffect(() => {
    if (!running) {
      return;
    }
    const timer = window.setInterval(() => dispatch({ type: "tick" }), REVEAL_MS);
    return () => window.clearInterval(timer);
  }, [running, dispatch]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const combo = event.ctrlKey || event.metaKey;
      if (combo && event.key.toLowerCase() === "k") {
        event.preventDefault();
        dispatch({ type: "palette", open: !state.paletteOpen });
        return;
      }
      if (combo && event.shiftKey && event.key.toLowerCase() === "f") {
        event.preventDefault();
        dispatch({ type: "explorerMode", mode: "content" });
        dispatch({ type: "drawer", open: true, tab: "files" });
        return;
      }
      if (combo && event.key.toLowerCase() === "e") {
        event.preventDefault();
        dispatch({ type: "drawer", open: !state.drawerOpen, tab: "files" });
        return;
      }
      if (event.key === "Escape") {
        if (state.paletteOpen) {
          dispatch({ type: "palette", open: false });
        } else if (state.drawerOpen) {
          dispatch({ type: "drawer", open: false });
        } else if (running) {
          dispatch({ type: "stop" });
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [dispatch, running, state.drawerOpen, state.paletteOpen]);

  return (
    <>
      <Sprite />
      <div className="app-shell" data-mode={state.mode}>
        <Sidebar onOpenMobile={() => setNavOpen(false)} />
        {navOpen ? (
          <div
            className="drawer-backdrop is-open lg:hidden"
            onClick={() => setNavOpen(false)}
            aria-hidden="true"
          />
        ) : null}
        <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
          <Header onToggleMobile={() => setNavOpen((open) => !open)} />
          {state.mode === "solo" ? (
            <SoloPane />
          ) : state.mode === "team" ? (
            <TeamPane />
          ) : (
            <SettingsPane />
          )}
        </div>
        <Drawer />
        <ApprovalPill />
      </div>
      <Palette />
      <ModalHost />
      <Toast />
    </>
  );
}

function ApprovalPill() {
  const { state, dispatch } = useStore();
  const viewingTarget =
    state.mode === "team" && state.activeRoomId === "ci-logs" && state.teamTab === "chat";
  if (state.teamDecision !== "pending" || viewingTarget) {
    return null;
  }
  return (
    <div className="floating-pill flex flex-wrap items-center gap-3 rounded-xl px-3.5 py-2.5">
      <div className="flex min-w-0 items-center gap-2">
        <span className="h-2 w-2 flex-none rounded-full bg-pending" />
        <span className="truncate text-[12.5px] font-medium">
          opencode chờ duyệt · <span className="mono">ci.yml</span>
        </span>
      </div>
      <div className="ml-auto flex items-center gap-1.5">
        <button
          type="button"
          className={`${BTN} h-7 px-2.5`}
          onClick={() => {
            dispatch({ type: "room", id: "ci-logs" });
            dispatch({ type: "mode", mode: "team" });
            dispatch({ type: "teamTab", tab: "chat" });
          }}
        >
          Xem
        </button>
        <button
          type="button"
          className="h-7 rounded-lg border border-line px-3 text-[11.5px] font-medium text-dim"
          onClick={() => dispatch({ type: "decision", decision: "denied" })}
        >
          Từ chối
        </button>
        <button
          type="button"
          className={`${PRIMARY} h-7 px-3.5 text-[11.5px]`}
          onClick={() => dispatch({ type: "decision", decision: "applied" })}
        >
          Cho phép
        </button>
      </div>
    </div>
  );
}
