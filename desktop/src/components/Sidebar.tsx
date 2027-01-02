import { useState } from "react";
import type { CSSProperties } from "react";
import { EMP_COLOR, EMPLOYEES } from "../data/mock";
import type { EmployeeKey } from "../data/mock";
import { useStore } from "../state/store";
import { Icon } from "./Icon";
import { useModal } from "./Overlays";
import { LABEL, PRIMARY, Seg, GHOST } from "./Ui";

/// A modal body is a snapshot element, so the field keeps its own typing state instead of Sidebar's.
function AddWorkspaceForm({ onDone }: { onDone: () => void }) {
  const { state, dispatch } = useStore();
  const modal = useModal();
  const [name, setName] = useState("");

  const submit = () => {
    const id =
      name
        .trim()
        .toLowerCase()
        .replace(/[^a-z0-9_-]/g, "-") || `demo-${Object.keys(state.workspaces).length + 1}`;
    dispatch({ type: "workspaceAdd", id });
    modal.close();
    onDone();
  };

  return (
    <>
      <h3 className="mb-1 text-[15.5px] font-semibold">Thêm workspace mới</h3>
      <p className="mb-3 text-[12.5px] text-dim">
        Tạo workspace cục bộ mới được bảo vệ bởi workspace jail.
      </p>
      <input
        autoFocus
        value={name}
        onChange={(event) => setName(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Enter") {
            submit();
          }
        }}
        placeholder="vd: lab-rust"
        className="mb-4 h-9 w-full rounded-lg border border-line bg-surface2 px-3 text-[13.5px] text-ink outline-none"
      />
      <div className="flex justify-end gap-2">
        <button type="button" onClick={modal.close} className={`${GHOST} h-8 border px-3 text-[12.5px]`}>
          Hủy
        </button>
        <button type="button" onClick={submit} className={`${PRIMARY} h-8 border-0 px-3.5 text-[12.5px]`}>
          Tạo workspace
        </button>
      </div>
    </>
  );
}

export function Sidebar({ onOpenMobile }: { onOpenMobile: () => void }) {
  const { state, dispatch } = useStore();
  const modal = useModal();
  const [popover, setPopover] = useState<{ key: EmployeeKey; top: number; left: number } | null>(null);
  const segMode = state.mode === "settings" ? state.prevMode : state.mode;

  const openAddWorkspace = () => {
    modal.open(<AddWorkspaceForm onDone={onOpenMobile} />);
  };

  return (
    <aside id="sidebar" className="sidebar">
      <div className="flex h-12 flex-none items-center gap-2 border-b border-line px-3.5">
        <Icon id="i-logo" size="m" className="text-native" />
        <span className="text-[15px] font-bold tracking-tight">felinum</span>
        <span className="mono ml-auto rounded-md border border-line bg-surface2 px-1.5 py-0.5 text-[10.5px] text-faint">
          v7.6 · local
        </span>
      </div>

      <div className="flex-none px-3 pb-2 pt-3">
        <Seg
          value={segMode}
          options={[
            ["solo", "Solo"],
            ["team", "Team"],
          ]}
          onChange={(mode) => dispatch({ type: "mode", mode })}
        />
      </div>

      <div className="min-h-0 flex-1 space-y-3 overflow-y-auto px-2.5 py-2">
        {state.mode === "team" ? (
          <>
            <div>
              <div className="mb-1 flex items-center justify-between px-2">
                <span className={LABEL}>Phòng</span>
                <button
                  type="button"
                  onClick={() => dispatch({ type: "roomAdd" })}
                  className="text-[11.5px] font-medium text-accent hover:underline"
                >
                  + Phòng mới
                </button>
              </div>
              <div className="space-y-0.5">
                {Object.values(state.rooms).map((room) => {
                  const active = room.id === state.activeRoomId;
                  return (
                    <button
                      key={room.id}
                      type="button"
                      onClick={() => dispatch({ type: "room", id: room.id })}
                      className={`mono flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-[13px] ${
                        active ? "bg-accent-soft font-semibold text-ink" : "text-dim"
                      }`}
                    >
                      <span className="truncate">{room.name}</span>
                      {room.id === "ci-logs" && state.teamDecision === "pending" ? (
                        <span className="ml-auto h-2 w-2 flex-none rounded-full bg-pending" />
                      ) : null}
                    </button>
                  );
                })}
              </div>
            </div>
            <div className="border-t border-line pt-2">
              <div className={`mb-1 px-2 ${LABEL}`}>Đồng nghiệp</div>
              <div className="space-y-0.5">
                {EMPLOYEES.map((employee) => (
                  <button
                    key={employee.key}
                    type="button"
                    onClick={(event) => {
                      const rect = event.currentTarget.getBoundingClientRect();
                      setPopover({ key: employee.key, top: rect.top, left: rect.right + 8 });
                    }}
                    className="flex w-full items-center gap-2.5 rounded-lg px-2 py-1.5 text-left hover:bg-white/5"
                  >
                    <span
                      className={`mono relative grid h-7 w-7 flex-none place-items-center rounded-lg border border-line2 bg-surface2 text-[11px] font-semibold ${EMP_COLOR[employee.key]}`}
                    >
                      {employee.mono}
                      <span
                        className={`absolute -bottom-0.5 -right-0.5 h-2 w-2 rounded-full border border-surface ${
                          employee.online ? "bg-ok" : "bg-faint"
                        }`}
                      />
                    </span>
                    <span className="min-w-0">
                      <span className="block truncate text-[12.5px] font-medium leading-tight">
                        {employee.name}
                      </span>
                      <span className="block truncate text-[11px] leading-tight text-faint">
                        {employee.role}
                      </span>
                    </span>
                  </button>
                ))}
              </div>
            </div>
            {popover === null ? null : <EmpPopover empKey={popover.key} top={popover.top} left={popover.left} onClose={() => setPopover(null)} />}
          </>
        ) : (
          <>
            <div className="mb-1 flex items-center justify-between px-2">
              <span className={LABEL}>Workspaces</span>
              <button
                type="button"
                onClick={openAddWorkspace}
                className="text-[11.5px] font-medium text-accent hover:underline"
              >
                + Workspace
              </button>
            </div>
            <div className="space-y-1">
              {Object.keys(state.workspaces).map((key) => {
                const open = state.wsOpen[key] === true;
                return (
                  <div key={key} className="rounded-lg">
                    <div className="flex items-center gap-1 rounded-lg px-1.5 py-1 text-dim">
                      <button
                        type="button"
                        onClick={() => dispatch({ type: "workspaceToggle", id: key })}
                        className="flex min-w-0 flex-1 items-center gap-1.5 text-left text-[12.5px] font-semibold"
                      >
                        <Icon
                          id="i-chev"
                          size="xs"
                          className={`transition-transform ${open ? "rotate-90" : ""}`}
                        />
                        <Icon id={open ? "i-folder-open" : "i-folder"} size="s" className="text-native" />
                        <span className="truncate">{key}</span>
                      </button>
                      <button
                        type="button"
                        title={`Phiên mới trong ${key}`}
                        onClick={() => {
                          if (key !== state.activeWorkspaceId) {
                            dispatch({ type: "workspace", id: key });
                          }
                          dispatch({ type: "sessionNew" });
                        }}
                        className="grid h-6 w-6 place-items-center rounded hover:bg-white/10"
                      >
                        <Icon id="i-plus" size="xs" />
                      </button>
                    </div>
                    {open ? (
                      <div className="ml-4 mt-0.5 space-y-0.5">
                        {(state.sessions[key] ?? []).map((session) => {
                          const active =
                            state.mode !== "team" &&
                            state.activeWorkspaceId === key &&
                            state.activeSessionId === session.id;
                          return (
                            <button
                              key={session.id}
                              type="button"
                              onClick={() => dispatch({ type: "session", id: session.id })}
                              className={`flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-[12.5px] ${
                                active ? "bg-accent-soft font-semibold text-ink" : "text-dim"
                              }`}
                            >
                              <span
                                className={`h-1.5 w-1.5 flex-none rounded-full ${
                                  active ? "bg-accent" : "bg-faint"
                                }`}
                              />
                              <span className="truncate">{session.title}</span>
                            </button>
                          );
                        })}
                      </div>
                    ) : null}
                  </div>
                );
              })}
            </div>
          </>
        )}
      </div>

      <div className="flex-none border-t border-line p-2.5">
        <button
          type="button"
          onClick={() => dispatch({ type: "mode", mode: "settings" })}
          className="flex h-9 w-full items-center gap-2 rounded-lg px-2.5 text-[13px] font-medium text-dim hover:bg-white/5"
        >
          <Icon id="i-gear" size="s" />
          <span>Cài đặt</span>
          <span className="mono ml-auto text-[11px] text-faint">MCP · Model</span>
        </button>
      </div>
    </aside>
  );
}

function EmpPopover({
  empKey,
  top,
  left,
  onClose,
}: {
  empKey: EmployeeKey;
  top: number;
  left: number;
  onClose: () => void;
}) {
  const employee = EMPLOYEES.find((item) => item.key === empKey);
  if (employee === undefined) {
    return null;
  }
  const style: CSSProperties = {
    top: Math.min(top, window.innerHeight - 150),
    left: Math.min(left, window.innerWidth - 270),
  };
  return (
    <div
      className="fixed z-50 w-64 rounded-xl border border-line bg-surface p-3.5 text-[12.5px] shadow-panel"
      style={style}
    >
      <div className="mb-2 flex items-center justify-between">
        <div className="text-[13.5px] font-semibold">{employee.name}</div>
        <span
          className={`rounded px-1.5 py-0.5 text-[11px] ${
            employee.online ? "bg-surface2 text-ok" : "bg-surface2 text-faint"
          }`}
        >
          {employee.online ? "trực tuyến" : "ngoại tuyến"}
        </span>
      </div>
      <div className="mb-2 text-[12px] text-dim">{employee.note}</div>
      <div className="flex justify-between border-t border-line pt-2 text-[11.5px]">
        <span className="text-faint">Lease</span>
        <span className="mono text-ink">{employee.lease}</span>
      </div>
      <button
        type="button"
        onClick={onClose}
        className="absolute right-2 top-2 text-[13px] text-faint hover:text-ink"
        aria-label="Đóng thẻ đồng nghiệp"
      >
        ×
      </button>
    </div>
  );
}
