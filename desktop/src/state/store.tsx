import { createContext, useContext, useMemo, useReducer } from "react";
import type { ReactNode } from "react";
import type { ApprovalMode } from "../protocol";
import type { WireFrame } from "../adapter/mock";
import { ciTurn, echoTurn } from "../adapter/mock";
import {
  AGENTS,
  DAG_UNITS,
  MCP_PRESETS,
  PROVIDERS,
  ROOMS,
  SESSIONS,
  WIRES,
  WORKSPACES,
} from "../data/mock";
import type {
  AgentRow,
  DagUnit,
  McpPreset,
  PatchState,
  Provider,
  Room,
  Session,
  Workspace,
} from "../data/mock";

export type Mode = "solo" | "team" | "settings";
export type TeamTab = "chat" | "board" | "dag";
export type SettingsTab = "mcp" | "providers" | "agents" | "ui";
export type DrawerTab = "diff" | "files" | "lease" | "wire" | "laws";
export type DrawerSize = "compact" | "wide" | "full";
export type ExplorerMode = "name" | "content";
export type CommentSource = "diff" | "file";
export type Theme = "dark" | "light";

export type CommentRef = { id: string; summary: string; detail: string };

export type LineComment = {
  id: string;
  source: CommentSource;
  file: string;
  line: number;
  text: string;
};

export type State = {
  theme: Theme;
  mode: Mode;
  prevMode: Mode;
  teamTab: TeamTab;
  settingsTab: SettingsTab;
  drawerOpen: boolean;
  drawerTab: DrawerTab;
  drawerSize: DrawerSize;
  diffLayout: "unified" | "split";
  approvalMode: ApprovalMode;
  activeModel: string;
  workspaces: Record<string, Workspace>;
  activeWorkspaceId: string;
  wsOpen: Record<string, boolean>;
  sessions: Record<string, Session[]>;
  activeSessionId: string;
  rooms: Record<string, Room>;
  activeRoomId: string;
  roomSeq: number;
  dagUnits: DagUnit[];
  selectedUnitId: string;
  teamDecision: PatchState;
  providers: Provider[];
  mcp: McpPreset[];
  agents: AgentRow[];
  openFileTabs: string[];
  activeFilePath: string;
  fileFilter: string;
  explorerMode: ExplorerMode;
  expandedDirs: string[];
  treeCollapsed: boolean;
  highlightLine: { path: string; line: number } | null;
  commentDraft: { source: CommentSource; file: string; line: number } | null;
  lineComments: LineComment[];
  frames: WireFrame[];
  revealed: number;
  queued: string[];
  steers: string[];
  chips: string[];
  commentRefs: CommentRef[];
  paletteOpen: boolean;
  toast: string | null;
};

const ciFrames = ciTurn();

export const initialState: State = {
  theme: "dark",
  mode: "solo",
  prevMode: "solo",
  teamTab: "chat",
  settingsTab: "mcp",
  drawerOpen: false,
  drawerTab: "files",
  drawerSize: "wide",
  diffLayout: "unified",
  approvalMode: "ask",
  activeModel: "Qwen3-32b · llama.cpp",
  workspaces: WORKSPACES,
  activeWorkspaceId: "felinum",
  wsOpen: { felinum: true, codinum: false, tempinum: false },
  sessions: SESSIONS,
  activeSessionId: "s-ci",
  rooms: ROOMS,
  activeRoomId: "ci-logs",
  roomSeq: 1,
  dagUnits: DAG_UNITS,
  selectedUnitId: "u2",
  teamDecision: "pending",
  providers: PROVIDERS,
  mcp: MCP_PRESETS,
  agents: AGENTS,
  openFileTabs: [".github/workflows/ci.yml", "xtask/src/laws.rs"],
  activeFilePath: ".github/workflows/ci.yml",
  fileFilter: "",
  explorerMode: "name",
  expandedDirs: [".github", ".github/workflows", "xtask", "xtask/src"],
  treeCollapsed: false,
  highlightLine: null,
  commentDraft: null,
  lineComments: [],
  frames: ciFrames,
  revealed: ciFrames.length,
  queued: [],
  steers: [],
  chips: [],
  commentRefs: [],
  paletteOpen: false,
  toast: null,
};

export type Action =
  | { type: "theme"; theme: Theme }
  | { type: "mode"; mode: Mode }
  | { type: "teamTab"; tab: TeamTab }
  | { type: "settingsTab"; tab: SettingsTab }
  | { type: "drawer"; open: boolean; tab?: DrawerTab }
  | { type: "drawerSize"; size: DrawerSize }
  | { type: "diffLayout"; layout: "unified" | "split" }
  | { type: "approvalMode"; mode: ApprovalMode }
  | { type: "model"; model: string }
  | { type: "workspace"; id: string }
  | { type: "workspaceAdd"; id: string }
  | { type: "workspaceToggle"; id: string }
  | { type: "session"; id: string }
  | { type: "sessionNew" }
  | { type: "sessionCompact" }
  | { type: "sessionFork" }
  | { type: "send"; prompt: string }
  | { type: "tick" }
  | { type: "stop" }
  | { type: "queue"; text: string }
  | { type: "unqueue"; index: number }
  | { type: "steerQueued"; index: number }
  | { type: "steer"; text: string }
  | { type: "decision"; decision: PatchState }
  | { type: "unit"; id: string }
  | { type: "unitRerun"; id: string }
  | { type: "room"; id: string }
  | { type: "roomAdd" }
  | { type: "roomSay"; text: string }
  | { type: "replay" }
  | { type: "mcpToggle"; id: string }
  | { type: "mcpAdd" }
  | { type: "providerAdd"; name: string; model: string }
  | { type: "agentCheck"; index: number }
  | { type: "openFile"; path: string; line?: number }
  | { type: "closeFile"; path: string }
  | { type: "fileFilter"; text: string }
  | { type: "explorerMode"; mode: ExplorerMode }
  | { type: "dirToggle"; path: string }
  | { type: "treeCollapse" }
  | { type: "chipAdd"; path: string }
  | { type: "chipRemove"; path: string }
  | { type: "commentDraft"; draft: State["commentDraft"] }
  | { type: "comment"; text: string }
  | { type: "commentRemove"; id: string }
  | { type: "commentClear" }
  | { type: "commentRefs" }
  | { type: "commentRefRemove"; index: number }
  | { type: "palette"; open: boolean }
  | { type: "toast"; message: string | null }
  | { type: "reset" };

const FOLD_NOTE =
  "**Đã nén ngữ cảnh từ phiên trước** (giảm xuống ~6%):\n- Mục tiêu: thu gọn đường dẫn artifact CI trong `.github/workflows/ci.yml` từ `xtask/out/` sang `xtask/out/verify-*/*.log`.\n- Trạng thái: sẵn sàng cho bước kiểm tra tiếp theo.";

export function activeSession(state: State): Session | undefined {
  return (state.sessions[state.activeWorkspaceId] ?? []).find(
    (item) => item.id === state.activeSessionId,
  );
}

function withSession(state: State, session: Session): State {
  const list = state.sessions[state.activeWorkspaceId] ?? [];
  return {
    ...state,
    sessions: {
      ...state.sessions,
      [state.activeWorkspaceId]: list.map((item) => (item.id === session.id ? session : item)),
    },
  };
}

function firstFile(state: State, workspaceId: string): string {
  return Object.keys(state.workspaces[workspaceId]?.files ?? {})[0] ?? "";
}

export function reducer(state: State, action: Action): State {
  const session = activeSession(state);
  switch (action.type) {
    case "theme":
      return { ...state, theme: action.theme };
    case "mode":
      return { ...state, prevMode: state.mode, mode: action.mode };
    case "teamTab":
      return { ...state, teamTab: action.tab };
    case "settingsTab":
      return { ...state, settingsTab: action.tab };
    case "drawer":
      return {
        ...state,
        drawerOpen: action.open,
        drawerTab: action.tab ?? state.drawerTab,
        commentDraft: null,
      };
    case "drawerSize":
      return { ...state, drawerSize: action.size };
    case "diffLayout":
      return {
        ...state,
        diffLayout: action.layout,
        drawerSize:
          action.layout === "split" && state.drawerSize === "compact" ? "wide" : state.drawerSize,
      };
    case "approvalMode":
      return { ...state, approvalMode: action.mode };
    case "model":
      return { ...state, activeModel: action.model, toast: `Đã chọn ${action.model}` };
    case "workspace":
      return {
        ...state,
        activeWorkspaceId: action.id,
        activeSessionId: (state.sessions[action.id] ?? [])[0]?.id ?? "",
        wsOpen: { ...state.wsOpen, [action.id]: true },
        openFileTabs: [firstFile(state, action.id)],
        activeFilePath: firstFile(state, action.id),
        frames: [],
        revealed: 0,
        chips: [],
        commentRefs: [],
        mode: "solo",
      };
    case "workspaceAdd": {
      if (state.workspaces[action.id] !== undefined) {
        return { ...state, toast: "Tên workspace đã tồn tại." };
      }
      const sessionId = `${action.id}-1`;
      return {
        ...state,
        workspaces: {
          ...state.workspaces,
          [action.id]: {
            id: action.id,
            name: action.id,
            branch: "main",
            ignored: ".git/, target/, node_modules/",
            files: {
              "README.md": {
                status: "A",
                content: `# ${action.id}\n\nWorkspace mới được thêm trong phiên.`,
              },
            },
          },
        },
        sessions: {
          ...state.sessions,
          [action.id]: [{ id: sessionId, title: "Phiên mới", empty: true, ctxPct: 4, msgs: [] }],
        },
        wsOpen: { ...state.wsOpen, [action.id]: true },
        activeWorkspaceId: action.id,
        activeSessionId: sessionId,
        openFileTabs: ["README.md"],
        activeFilePath: "README.md",
        frames: [],
        revealed: 0,
        toast: `Đã thêm workspace ${action.id}.`,
      };
    }
    case "workspaceToggle":
      return { ...state, wsOpen: { ...state.wsOpen, [action.id]: !state.wsOpen[action.id] } };
    case "session": {
      const frames = action.id === "s-ci" ? ciTurn() : [];
      return {
        ...state,
        activeSessionId: action.id,
        frames,
        revealed: frames.length,
        chips: [],
        commentRefs: [],
        mode: "solo",
      };
    }
    case "sessionNew": {
      const id = `s-${Date.now().toString(36)}`;
      const workspaceId = state.activeWorkspaceId;
      const file = firstFile(state, workspaceId);
      return {
        ...state,
        sessions: {
          ...state.sessions,
          [workspaceId]: [
            { id, title: "Phiên mới", empty: true, ctxPct: 4, msgs: [] },
            ...(state.sessions[workspaceId] ?? []),
          ],
        },
        activeWorkspaceId: workspaceId,
        activeSessionId: id,
        wsOpen: { ...state.wsOpen, [workspaceId]: true },
        openFileTabs: [file],
        activeFilePath: file,
        frames: [],
        revealed: 0,
        mode: "solo",
      };
    }
    case "sessionCompact": {
      if (session === undefined) {
        return state;
      }
      const id = `s-cmp-${Date.now().toString(36)}`;
      return {
        ...state,
        sessions: {
          ...state.sessions,
          [state.activeWorkspaceId]: [
            {
              id,
              title: `Tóm tắt · ${session.title}`,
              empty: false,
              ctxPct: 6,
              msgs: [{ who: "assistant", text: FOLD_NOTE }],
            },
            ...(state.sessions[state.activeWorkspaceId] ?? []),
          ],
        },
        activeSessionId: id,
        frames: [],
        revealed: 0,
        mode: "solo",
        toast: "Đã nén ngữ cảnh sang phiên mới (~6%).",
      };
    }
    case "sessionFork": {
      if (session === undefined) {
        return state;
      }
      const id = `s-fork-${Date.now().toString(36)}`;
      const frames = ciTurn();
      return {
        ...state,
        sessions: {
          ...state.sessions,
          [state.activeWorkspaceId]: [
            {
              id,
              title: "Nhánh · ci-logs (ck-2)",
              empty: false,
              ctxPct: session.ctxPct,
              patch: "pending",
              msgs: [
                {
                  who: "assistant",
                  text: `Đã rẽ nhánh từ checkpoint \`ck-2\` của phiên **${session.title}**. Lịch sử gốc được giữ nguyên.`,
                },
                ...session.msgs,
              ],
            },
            ...(state.sessions[state.activeWorkspaceId] ?? []),
          ],
        },
        activeSessionId: id,
        frames,
        revealed: frames.length,
        mode: "solo",
        toast: "Đã tạo nhánh mới từ checkpoint ck-2.",
      };
    }
    case "send": {
      if (session === undefined) {
        return state;
      }
      const frames = [...state.frames, ...echoTurn(action.prompt)];
      const next = withSession(state, {
        ...session,
        empty: false,
        title: session.empty ? action.prompt.slice(0, 34) : session.title,
        ctxPct: Math.min(96, session.ctxPct + 6),
        msgs: [...session.msgs, { who: "user", text: action.prompt }],
      });
      return { ...next, frames, steers: [], chips: [], commentRefs: [] };
    }
    case "tick":
      return state.revealed < state.frames.length
        ? { ...state, revealed: state.revealed + 1 }
        : state;
    case "stop":
      return { ...state, revealed: state.frames.length, toast: "Đã dừng lượt đang chạy." };
    case "queue":
      return { ...state, queued: [...state.queued, action.text] };
    case "unqueue":
      return { ...state, queued: state.queued.filter((_, index) => index !== action.index) };
    case "steerQueued": {
      const text = state.queued[action.index];
      if (text === undefined) {
        return state;
      }
      return {
        ...state,
        queued: state.queued.filter((_, index) => index !== action.index),
        steers: [...state.steers, text],
        toast: "Đã lái hướng vào bước tiếp theo.",
      };
    }
    case "steer":
      return { ...state, steers: [...state.steers, action.text] };
    case "decision": {
      const units = state.dagUnits.map((unit) => ({ ...unit, logs: [...unit.logs] }));
      const patch: PatchState = action.decision;
      if (patch === "applied") {
        for (const unit of units) {
          if (unit.id === "u2") {
            unit.status = "done";
            unit.col = "ready";
            unit.leaseOwner = "đã giải phóng";
            unit.logs.push("[04:06] đã áp dụng bản vá ci.yml");
          }
          if (unit.id === "u3") {
            unit.status = "doing";
            unit.col = "review";
            unit.leaseOwner = "đang giữ (read)";
            unit.logs.push("[04:06] đã mở khóa sau khi u2 hoàn tất");
          }
        }
      } else if (patch === "denied") {
        for (const unit of units) {
          if (unit.id === "u2") {
            unit.status = "blocked";
            unit.col = "need";
            unit.leaseOwner = "từ chối";
            unit.logs.push("[04:06] bạn đã từ chối bản vá");
          }
        }
      }
      const next = session === undefined ? state : withSession(state, { ...session, patch });
      return {
        ...next,
        dagUnits: units,
        teamDecision: patch,
        toast:
          patch === "applied"
            ? "Đã cho phép · opencode tiếp tục."
            : patch === "denied"
              ? "Đã từ chối bản vá ci.yml."
              : "Đã khôi phục bản vá (ck-2).",
      };
    }
    case "unit":
      return { ...state, selectedUnitId: action.id };
    case "unitRerun":
      return {
        ...state,
        dagUnits: state.dagUnits.map((unit) =>
          unit.id === action.id
            ? {
                ...unit,
                status: "done",
                col: "ready",
                leaseOwner: "đã giải phóng",
                logs: [
                  ...unit.logs,
                  `[04:07] chạy lại đơn vị ${unit.id}…`,
                  `[04:07] hoàn tất ${unit.id} ✓`,
                ],
              }
            : unit,
        ),
        toast: `Đã chạy lại xong ${action.id}.`,
      };
    case "room":
      return { ...state, activeRoomId: action.id };
    case "roomAdd": {
      const id = `phong-${state.roomSeq + 1}`;
      return {
        ...state,
        roomSeq: state.roomSeq + 1,
        rooms: {
          ...state.rooms,
          [id]: {
            id,
            name: `#${id}`,
            revision: "rev 1 · chưa khóa",
            empty: true,
            replayStep: 0,
            messages: [],
          },
        },
        activeRoomId: id,
        teamTab: "chat",
      };
    }
    case "roomSay": {
      const room = state.rooms[state.activeRoomId];
      if (room === undefined) {
        return state;
      }
      return {
        ...state,
        rooms: {
          ...state.rooms,
          [state.activeRoomId]: {
            ...room,
            empty: false,
            messages: [...room.messages, { who: "felinum", at: "04:08", text: action.text }],
          },
        },
      };
    }
    case "replay": {
      const room = state.rooms[state.activeRoomId];
      if (room === undefined) {
        return state;
      }
      const step = (room.replayStep % WIRES.length) + 1;
      return {
        ...state,
        rooms: { ...state.rooms, [state.activeRoomId]: { ...room, replayStep: step } },
        toast: `Đang phát lại frame seq ${step} của handoff.ndjson.`,
      };
    }
    case "mcpToggle":
      return {
        ...state,
        mcp: state.mcp.map((preset) =>
          preset.id === action.id ? { ...preset, on: !preset.on } : preset,
        ),
      };
    case "mcpAdd":
      return {
        ...state,
        mcp: [
          ...state.mcp,
          {
            id: `mcp-${Date.now().toString(36)}`,
            name: "sqlite-local (tùy chỉnh)",
            note: "stdio subprocess",
            on: false,
          },
        ],
        toast: "Đã thêm preset MCP.",
      };
    case "providerAdd": {
      const model = `${action.model} · ${action.name}`;
      return {
        ...state,
        providers: [
          { name: action.name, model, price: "no data", note: "vừa thêm thủ công", local: true },
          ...state.providers,
        ],
        activeModel: model,
        toast: `Đã thêm ${action.model} vào menu Model.`,
      };
    }
    case "agentCheck":
      return {
        ...state,
        agents: state.agents.map((agent, index) =>
          index === action.index
            ? {
                ...agent,
                status:
                  agent.kind === "ACP"
                    ? "Khuyến nghị: sẵn sàng (kiểm tra cục bộ)"
                    : "Cần cấu hình cờ spawn thủ công",
              }
            : agent,
        ),
      };
    case "openFile": {
      const tabs = [
        ...state.openFileTabs.filter((path) => path !== action.path),
        action.path,
      ].slice(-5);
      const dirs: string[] = [];
      const parts = action.path.split("/");
      for (let i = 1; i < parts.length; i += 1) {
        dirs.push(parts.slice(0, i).join("/"));
      }
      return {
        ...state,
        openFileTabs: tabs,
        activeFilePath: action.path,
        expandedDirs: [...new Set([...state.expandedDirs, ...dirs])],
        highlightLine: action.line === undefined ? null : { path: action.path, line: action.line },
        drawerOpen: true,
        drawerTab: "files",
        commentDraft: null,
      };
    }
    case "closeFile": {
      const tabs = state.openFileTabs.filter((path) => path !== action.path);
      return {
        ...state,
        openFileTabs: tabs,
        activeFilePath:
          state.activeFilePath === action.path
            ? (tabs[0] ?? firstFile(state, state.activeWorkspaceId))
            : state.activeFilePath,
      };
    }
    case "fileFilter":
      return { ...state, fileFilter: action.text };
    case "explorerMode":
      return { ...state, explorerMode: action.mode };
    case "dirToggle":
      return {
        ...state,
        expandedDirs: state.expandedDirs.includes(action.path)
          ? state.expandedDirs.filter((path) => path !== action.path)
          : [...state.expandedDirs, action.path],
      };
    case "treeCollapse":
      return { ...state, treeCollapsed: !state.treeCollapsed };
    case "chipAdd":
      return state.chips.includes(action.path)
        ? state
        : {
            ...state,
            chips: [...state.chips, action.path],
            toast: `Đã đính ${action.path} vào ô chat.`,
          };
    case "chipRemove":
      return { ...state, chips: state.chips.filter((path) => path !== action.path) };
    case "commentDraft":
      return { ...state, commentDraft: action.draft };
    case "comment": {
      if (state.commentDraft === null || action.text.trim() === "") {
        return { ...state, commentDraft: null };
      }
      return {
        ...state,
        lineComments: [
          ...state.lineComments,
          { id: `lc-${Date.now().toString(36)}`, ...state.commentDraft, text: action.text.trim() },
        ],
        commentDraft: null,
      };
    }
    case "commentRemove":
      return { ...state, lineComments: state.lineComments.filter((item) => item.id !== action.id) };
    case "commentClear":
      return { ...state, lineComments: [], toast: "Đã xóa mọi ghi chú dòng." };
    case "commentRefs": {
      const summary =
        `${state.lineComments.length} ghi chú: ` +
        state.lineComments.map((item) => `${item.file.split("/").pop()}:${item.line}`).join(", ");
      const detail = state.lineComments
        .map((item) => `> ${item.file}:${item.line} — ${item.text}`)
        .join("\n");
      return {
        ...state,
        lineComments: [],
        commentRefs: [...state.commentRefs, { id: `cr-${Date.now().toString(36)}`, summary, detail }],
        mode: "solo",
        toast: "Đã đính ghi chú dòng vào ô chat.",
      };
    }
    case "commentRefRemove":
      return { ...state, commentRefs: state.commentRefs.filter((_, i) => i !== action.index) };
    case "palette":
      return { ...state, paletteOpen: action.open };
    case "toast":
      return { ...state, toast: action.message };
    case "reset":
      return {
        ...initialState,
        theme: state.theme,
        workspaces: WORKSPACES,
        toast: "Đã đặt lại dữ liệu mẫu.",
      };
  }
}

export function isRunning(state: State): boolean {
  return state.revealed < state.frames.length;
}

type Store = { state: State; dispatch: (action: Action) => void };

const StoreContext = createContext<Store | null>(null);

export function StoreProvider({ children }: { children: ReactNode }) {
  const [state, dispatch] = useReducer(reducer, initialState);
  const value = useMemo(() => ({ state, dispatch }), [state]);
  return <StoreContext.Provider value={value}>{children}</StoreContext.Provider>;
}

export function useStore(): Store {
  const store = useContext(StoreContext);
  if (store === null) {
    throw new Error("useStore must run inside StoreProvider");
  }
  return store;
}
