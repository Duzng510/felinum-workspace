import type { ReactNode } from "react";
import { BOARD_COLUMNS, EMPLOYEES, EMP_COLOR, PLAN_REVISION, TEAM_PLAN, WIRES } from "../data/mock";
import type { DagUnit, EmployeeKey, PatchState, Room, UnitStatus } from "../data/mock";
import { useStore } from "../state/store";
import type { TeamTab } from "../state/store";
import { Composer } from "./Composer";
import { RichText } from "./Code";
import { Icon } from "./Icon";
import { BTN, CARD, PRIMARY, Seg } from "./Ui";

const TABS: [TeamTab, string][] = [
  ["chat", "Trò chuyện"],
  ["board", "Bảng việc"],
  ["dag", "Sơ đồ"],
];

const TAB_ICON: Record<TeamTab, string> = { chat: "i-chat", board: "i-board", dag: "i-dag" };

const STATUS_TONE: Record<UnitStatus, string> = {
  done: "text-ok",
  doing: "text-accent",
  pending: "text-pending",
  blocked: "text-danger",
};

const STATUS_VAR: Record<UnitStatus, string> = {
  done: "var(--color-ok)",
  doing: "var(--color-accent)",
  pending: "var(--color-pending)",
  blocked: "var(--color-danger)",
};

export function TeamPane() {
  const { state, dispatch } = useStore();
  const room = state.rooms[state.activeRoomId];
  if (room === undefined) {
    return null;
  }

  return (
    <section className="stage-flex" style={{ background: "var(--color-bg)" }}>
      <div className="flex h-11 flex-none items-center gap-3 border-b border-line bg-surface px-4">
        <div className="flex min-w-0 items-center gap-2">
          <span className="mono truncate text-[13.5px] font-semibold">{room.name}</span>
          <span className="mono hidden rounded border border-line bg-surface2 px-1.5 py-0.5 text-[11px] text-faint sm:inline">
            {room.revision}
          </span>
        </div>
        <Seg
          value={state.teamTab}
          options={TABS.map(
            ([key, label]): [TeamTab, ReactNode] => [
              key,
              <>
                <Icon id={TAB_ICON[key]} size="xs" />
                <span>{label}</span>
              </>,
            ],
          )}
          onChange={(tab) => dispatch({ type: "teamTab", tab })}
          wrap="flex items-center gap-1 rounded-lg border border-line bg-surface2 p-0.5"
          item="flex h-7 items-center gap-1.5 rounded-md px-2.5 text-[12px] font-medium"
          active="bg-surface text-ink shadow-[0_1px_2px_rgb(0_0_0/0.12)]"
        />
        <div className="ml-auto flex items-center gap-2">
          <button
            type="button"
            className={`${BTN} flex h-7 items-center gap-1.5 px-2.5`}
            onClick={() => dispatch({ type: "replay" })}
          >
            <span className="hidden sm:inline">Phát lại handoff.ndjson</span>
            <span className="sm:hidden">Replay</span>
            <span className="mono text-[10.5px] text-accent">
              {room.replayStep}/{WIRES.length}
            </span>
          </button>
        </div>
      </div>

      {state.teamTab === "chat" ? (
        <TeamChat room={room} decision={state.teamDecision} />
      ) : state.teamTab === "board" ? (
        <TeamBoard />
      ) : (
        <TeamDag />
      )}
    </section>
  );
}

function TeamChat({ room, decision }: { room: Room; decision: PatchState }) {
  const { dispatch } = useStore();
  return (
    <div className={`stage-flex ${room.empty ? "is-centered" : ""}`}>
      <div className="spacer-top" />
      {room.empty ? (
        <div className="px-5 pb-4 text-center">
          <div className="chat-container">
            <h2 className="mb-1 text-[20px] font-semibold tracking-tight">{room.name}</h2>
            <p className="text-[13.5px] text-dim">
              Phòng mới chưa có tin nhắn. Gọi <span className="mono">@opencode</span> hoặc{" "}
              <span className="mono">@codex</span> để giao việc.
            </p>
          </div>
        </div>
      ) : (
        <div className="min-h-0 flex-1 overflow-y-auto px-5 py-5">
          <div className="chat-container chat-body space-y-4">
            {room.messages.map((msg, index) => {
              const employee = EMPLOYEES.find((item) => item.key === (msg.who as EmployeeKey));
              const mono = employee?.mono ?? "BẠN";
              const name = employee?.name ?? msg.who;
              const tone = employee === undefined ? "text-accent" : EMP_COLOR[employee.key];
              return (
                <div key={index} className="reveal flex gap-3">
                  <span
                    className={`mono grid h-8 w-8 flex-none place-items-center rounded-lg border border-line2 bg-surface2 text-[11px] font-semibold ${tone}`}
                  >
                    {mono}
                  </span>
                  <div className="min-w-0 flex-1">
                    <div className="flex items-baseline gap-2">
                      <span className={`text-[13.5px] font-semibold ${tone}`}>{name}</span>
                      <span className="text-[11.5px] text-faint">{employee?.role ?? "operator"}</span>
                      <span className="mono text-[11px] text-faint">{msg.at}</span>
                    </div>
                    <div className="mt-0.5">
                      <RichText
                        text={msg.text}
                        onOpenFile={(path) => dispatch({ type: "openFile", path })}
                      />
                    </div>
                    {msg.card ? <HandoffBubble decision={decision} /> : null}
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      )}
      <Composer target="team" />
      <div className="spacer-bottom" />
    </div>
  );
}

function HandoffBubble({ decision }: { decision: PatchState }) {
  const { dispatch } = useStore();
  const unit = TEAM_PLAN.units.find((item) => item.unit_id === "u2");
  const pending = decision === "pending";
  const tone = pending ? "text-pending" : decision === "applied" ? "text-ok" : "text-danger";
  return (
    <div
      className={`${CARD} mt-2.5 max-w-[560px] p-3.5 ${pending ? "card-pending-bar" : ""}`}
    >
      <div className="mb-1 flex items-center justify-between gap-2 text-[13px] font-medium">
        <span>{unit?.unit_id} · {unit?.objective}</span>
        <span className={`mono text-[11px] ${tone}`}>
          {pending ? "chờ duyệt · write" : decision === "applied" ? "đã cho phép" : "đã từ chối"}
        </span>
      </div>
      <div className="mono mb-2.5 text-[12px] text-dim">
        {unit?.scope.write[0]}{" "}
        <span className="ml-1 rounded-full bg-surface2 px-1.5 py-0.5 text-[10.5px]">
          <span className="text-ok">+1</span> <span className="text-danger">−1</span>
        </span>
      </div>
      {pending ? (
        <div className="flex items-center justify-end gap-2 border-t border-line pt-2">
          <button
            type="button"
            className="h-7 rounded-lg border border-line px-3 text-[12px] font-medium text-dim"
            onClick={() => dispatch({ type: "decision", decision: "denied" })}
          >
            Từ chối
          </button>
          <button
            type="button"
            className={`${PRIMARY} h-7 px-3.5 text-[12px] text-white`}
            onClick={() => dispatch({ type: "decision", decision: "applied" })}
          >
            Cho phép
          </button>
        </div>
      ) : null}
    </div>
  );
}

function TeamBoard() {
  const { state, dispatch } = useStore();
  return (
    <div className="min-h-0 flex-1 overflow-y-auto p-5">
      <div className="mx-auto grid max-w-[1160px] gap-3.5 sm:grid-cols-2 lg:grid-cols-4">
        {BOARD_COLUMNS.map((column) => {
          const items = state.dagUnits.filter((unit) => unit.col === column.col);
          return (
            <div key={column.col} className={`${CARD} min-h-[180px] space-y-2.5 p-3`}>
              <div className="flex items-center gap-2 text-[12.5px] font-semibold">
                <span className={`h-2 w-2 rounded-full ${column.dot}`} />
                <span>{column.label}</span>
                <span className="mono ml-auto text-[11px] text-faint">{items.length}</span>
              </div>
              {items.length === 0 ? (
                <div className="py-6 text-center text-[12px] text-faint">Trống</div>
              ) : (
                items.map((unit) => (
                  <button
                    key={unit.id}
                    type="button"
                    onClick={() => {
                      dispatch({ type: "unit", id: unit.id });
                      dispatch({ type: "drawer", open: true, tab: "lease" });
                    }}
                    className="w-full rounded-lg border border-line bg-surface2 p-2.5 text-left transition-colors hover:border-accent"
                  >
                    <div className="mono mb-1 flex justify-between text-[11px]">
                      <span className="font-semibold">{unit.id}</span>
                      <span className={STATUS_TONE[unit.status]}>{unit.status}</span>
                    </div>
                    <div className="text-[12.5px]">{unit.title}</div>
                    <div className="mt-1.5 text-[11px] text-dim">@{unit.cli}</div>
                  </button>
                ))
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}

function TeamDag() {
  const { state, dispatch } = useStore();
  const waves = [...new Set(state.dagUnits.map((unit) => unit.wave))].sort((a, b) => a - b);
  const selected =
    state.dagUnits.find((unit) => unit.id === state.selectedUnitId) ?? state.dagUnits[0];

  return (
    <div className="min-h-0 flex-1 space-y-4 overflow-y-auto p-5">
      <div className="mx-auto max-w-[1020px] space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="text-[13px] text-dim">
            Bấm vào từng đơn vị để mở chi tiết lease, phạm vi tệp, log gần đây và chạy lại.
          </div>
          <span className="mono text-[11.5px] text-faint">Wave DAG · animated</span>
        </div>

        <div className={`${CARD} relative overflow-x-auto p-6`}>
          <DagLinks waves={waves} units={state.dagUnits} />
          <div className="relative grid min-w-[740px] items-center gap-10" style={{ gridTemplateColumns: `repeat(${waves.length}, minmax(0, 1fr))` }}>
            {waves.map((wave) => {
              const row = state.dagUnits.filter((unit) => unit.wave === wave);
              return (
                <div key={wave} className="space-y-4">
                  <div className="mb-2 text-[11px] font-semibold uppercase tracking-wider text-faint">
                    Wave {wave}
                  </div>
                  {row.map((unit) => (
                    <button
                      key={unit.id}
                      type="button"
                      onClick={() => dispatch({ type: "unit", id: unit.id })}
                      className={`w-full rounded-xl border p-3 text-left transition-all ${
                        unit.id === selected?.id
                          ? "border-accent shadow-[0_0_0_2px_var(--color-accent-soft)]"
                          : "border-line"
                      }`}
                      style={{ background: "var(--color-surface2)" }}
                    >
                      <div className="mono mb-1 flex items-center justify-between text-[11.5px]">
                        <strong>{unit.id}</strong>
                        <span className={STATUS_TONE[unit.status]}>{unit.status}</span>
                      </div>
                      <div className="mb-1 text-[12.5px] font-medium">{unit.title}</div>
                      <div className="text-[11px] text-dim">@{unit.cli}</div>
                    </button>
                  ))}
                </div>
              );
            })}
          </div>
        </div>

        {selected === undefined ? null : <UnitInspector unit={selected} />}
      </div>
    </div>
  );
}

// Connectors are drawn from the plan's depends_on edges (the wire shape), positioned by wave index,
// so the stage stays correct when the mock grows beyond the prototype's fixed four units.
function DagLinks({ waves, units }: { waves: number[]; units: DagUnit[] }) {
  const columns = Math.max(1, waves.length);
  const colX = (wave: number) => (900 / columns) * (waves.indexOf(wave) + 0.5);
  const rowY = (unit: DagUnit) => {
    const row = units.filter((item) => item.wave === unit.wave);
    return 110 + (row.indexOf(unit) - (row.length - 1) / 2) * 92;
  };
  return (
    <svg
      className="pointer-events-none absolute inset-0 h-full w-full"
      viewBox="0 0 900 220"
      preserveAspectRatio="none"
      aria-hidden="true"
    >
      {units.map((unit) =>
        unitDependsOn(unit.id).map((parent) => {
          const from = units.find((item) => item.id === parent);
          if (from === undefined) {
            return null;
          }
          const x1 = colX(from.wave) + 105;
          const x2 = colX(unit.wave) - 105;
          const y1 = rowY(from);
          const y2 = rowY(unit);
          const mid = (x1 + x2) / 2;
          return (
            <path
              key={`${parent}-${unit.id}`}
              d={`M ${x1} ${y1} C ${mid} ${y1}, ${mid} ${y2}, ${x2} ${y2}`}
              fill="none"
              stroke={STATUS_VAR[unit.status]}
              strokeWidth={2}
              strokeDasharray="5 5"
              className="dash-flow"
            />
          );
        }),
      )}
    </svg>
  );
}

function unitDependsOn(unitId: string): string[] {
  return TEAM_PLAN.units.find((unit) => unit.unit_id === unitId)?.depends_on ?? [];
}

function UnitInspector({ unit }: { unit: DagUnit }) {
  const { dispatch } = useStore();
  return (
    <div className={`${CARD} p-5`}>
      <div className="mb-3 flex flex-wrap items-start justify-between gap-4">
        <div>
          <div className="mb-1 flex items-center gap-2">
            <span className="mono text-[15px] font-bold">{unit.id}</span>
            <span className="text-[14.5px] font-semibold">{unit.title}</span>
            <span
              className={`mono rounded-full border border-line px-2 py-0.5 text-[11px] ${STATUS_TONE[unit.status]}`}
            >
              {unit.status}
            </span>
          </div>
          <div className="text-[12.5px] text-dim">
            Phụ trách: <span className="mono">@{unit.cli}</span> · Lease:{" "}
            <span className="mono text-ink">{unit.leaseOwner}</span> ·{" "}
            <span className="mono text-faint">rev {PLAN_REVISION.slice(0, 7)}</span>
          </div>
        </div>
        <button
          type="button"
          className={`${BTN} flex h-8 items-center gap-1.5 px-3`}
          onClick={() => dispatch({ type: "unitRerun", id: unit.id })}
        >
          <Icon id="i-reset" size="xs" /> Chạy lại đơn vị
        </button>
      </div>
      <div className="mb-3 flex flex-wrap items-center gap-1.5">
        <span className="text-[12px] text-faint">Phạm vi tệp:</span>
        {unit.scope.map((path) => (
          <button
            key={path}
            type="button"
            className="file-link"
            onClick={() => {
              dispatch({ type: "openFile", path });
              dispatch({ type: "drawer", open: true, tab: "files" });
            }}
          >
            {path}
          </button>
        ))}
      </div>
      <div className="mono space-y-1 rounded-xl border border-line bg-surface2 p-3 text-[12px] text-dim">
        {unit.logs.map((line, index) => (
          <div key={index}>{line}</div>
        ))}
      </div>
    </div>
  );
}
