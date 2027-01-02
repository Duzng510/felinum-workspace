import { useState } from "react";
import type { ReactNode } from "react";
import { CI_DIFF_LINES, GATE_LINES, HANDOFF_CARDS, TEAM_PLAN, WIRES } from "../data/mock";
import type { DiffLine, FileEntry } from "../data/mock";
import { useStore } from "../state/store";
import type { DrawerTab, State } from "../state/store";
import { byteLength, fmtBytes, Hl, langOf } from "./Code";
import { Icon } from "./Icon";
import { ModalActions, useModal } from "./Overlays";
import { BTN, CARD, GHOST, PRIMARY, Seg, copyText } from "./Ui";

type CommentDraft = State["commentDraft"];

const DTABS: [DrawerTab, string][] = [
  ["diff", "Diff"],
  ["files", "Tệp"],
  ["lease", "Lease & đơn vị"],
  ["wire", "Wire"],
  ["laws", "Luật"],
];

const CI_FILE = ".github/workflows/ci.yml";

export function Drawer() {
  const { state, dispatch } = useStore();
  return (
    <>
      <div
        className={`drawer-backdrop ${state.drawerOpen ? "is-open" : ""}`}
        onClick={() => dispatch({ type: "drawer", open: false })}
      />
      <aside className={`drawer is-${state.drawerSize} ${state.drawerOpen ? "is-open" : ""}`}>
        <div className="flex h-12 flex-none items-center gap-2 border-b border-line bg-surface px-3">
          <Seg
            value={state.drawerTab}
            options={DTABS}
            onChange={(tab) => dispatch({ type: "drawer", open: true, tab })}
            wrap="flex min-w-0 items-center gap-1 overflow-x-auto"
            item="h-7 whitespace-nowrap rounded-md px-2.5 text-[12.5px] font-medium"
            active="bg-surface2 text-ink"
          />
          <div className="ml-auto flex flex-none items-center gap-1.5">
            <div className="hidden items-center gap-0.5 rounded-lg border border-line bg-surface2 p-0.5 text-[11px] sm:flex">
              <Seg
                value={state.drawerSize}
                options={[
                  ["compact", "Gọn"],
                  ["wide", "Rộng"],
                  ["full", "Toàn cảnh"],
                ]}
                onChange={(size) => dispatch({ type: "drawerSize", size })}
                wrap="flex items-center gap-0.5"
                item="rounded px-2 py-0.5 font-medium"
                active="bg-surface text-ink shadow-[0_1px_2px_rgb(0_0_0/0.12)]"
              />
            </div>
            <button
              type="button"
              aria-label="Đóng ngăn bên"
              className="grid h-7 w-7 place-items-center rounded-md text-dim transition-colors hover:text-ink"
              onClick={() => dispatch({ type: "drawer", open: false })}
            >
              <Icon id="i-x" size="s" />
            </button>
          </div>
        </div>

        <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
          <div
            className={
              state.drawerTab === "files"
                ? "min-h-0 flex-1 overflow-hidden"
                : "min-h-0 flex-1 overflow-y-auto p-4"
            }
          >
            {state.drawerTab === "diff" ? (
              <DiffTab />
            ) : state.drawerTab === "files" ? (
              <FilesTab />
            ) : state.drawerTab === "lease" ? (
              <LeaseTab />
            ) : state.drawerTab === "wire" ? (
              <WireTab />
            ) : (
              <LawsTab />
            )}
          </div>
          <CommentsFooter />
        </div>
      </aside>
    </>
  );
}

function PaneTitle({ children }: { children: ReactNode }) {
  return (
    <div className="mb-2 text-[11.5px] font-semibold uppercase tracking-wider text-faint">
      {children}
    </div>
  );
}

function DiffTab() {
  const { state, dispatch } = useStore();
  const split = state.diffLayout === "split";
  const added = CI_DIFF_LINES.filter((line) => line.k === "+").length;
  const removed = CI_DIFF_LINES.filter((line) => line.k === "-").length;

  return (
    <>
      <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
        <div className="mono text-[12.5px] font-medium">
          {CI_FILE}{" "}
          <span className="ml-1.5 rounded-full bg-surface2 px-2 py-0.5 text-[11px] font-normal text-dim">
            Sửa {removed} dòng · <span className="text-ok">+{added}</span>{" "}
            <span className="text-danger">−{removed}</span>
          </span>
        </div>
        <div className="flex items-center gap-2">
          <Seg
            value={state.diffLayout}
            options={[
              ["unified", "1 cột"],
              ["split", "2 cột"],
            ]}
            onChange={(layout) => dispatch({ type: "diffLayout", layout })}
            wrap="flex items-center gap-0.5 rounded-lg border border-line bg-surface2 p-0.5 text-[11.5px]"
            item="rounded px-2 py-0.5 font-medium"
            active="bg-surface text-ink shadow-[0_1px_2px_rgb(0_0_0/0.12)]"
          />
          <button
            type="button"
            className={`${BTN} flex h-7 items-center gap-1 px-2.5`}
            onClick={async () => {
              const ok = await copyText(
                CI_DIFF_LINES.map((line) => `${line.k}${line.t}`).join("\n"),
              );
              dispatch({
                type: "toast",
                message: ok ? "Đã sao chép patch." : "Trình duyệt chặn clipboard.",
              });
            }}
          >
            <Icon id="i-copy" size="xs" /> Copy patch
          </button>
        </div>
      </div>

      <div className={`${CARD} overflow-x-auto py-1.5 mono bg-surface2`}>
        {split ? <SplitDiff /> : <UnifiedDiff />}
      </div>
      <p className="mt-2 text-[11.5px] text-faint">
        Bấm vào số dòng để ghim ghi chú review trực tiếp.
      </p>
    </>
  );
}

type SplitRow = {
  l: number | null;
  lt: string;
  lk: " " | "+" | "-";
  r: number | null;
  rt: string;
  rk: " " | "+" | "-";
};

function UnifiedDiff() {
  const { state, dispatch } = useStore();
  return (
    <>
      {CI_DIFF_LINES.map((line, index) => (
        <div key={index}>
          <div className={`cline ${line.k === "+" ? "add" : line.k === "-" ? "del" : ""}`}>
            <button
              type="button"
              className="cln-btn"
              title={`Thêm ghi chú dòng ${line.n}`}
              onClick={() =>
                dispatch({
                  type: "commentDraft",
                  draft: { source: "diff", file: CI_FILE, line: line.n },
                })
              }
            >
              {line.n}
            </button>
            <span className="csym">{line.k === " " ? "" : line.k}</span>
            <span>
              <Hl src={line.t} lang="yml" />
            </span>
          </div>
          {line.k === "-" ? null : (
            <CommentCards source="diff" file={CI_FILE} line={line.n} draft={state.commentDraft} />
          )}
        </div>
      ))}
    </>
  );
}

function SplitDiff() {
  const { state, dispatch } = useStore();
  return (
    <>
      <div className="split-grid border-b border-line bg-surface px-2 py-1.5 text-[11px] font-semibold text-faint">
        <div>Trước (main)</div>
        <div>Sau (đề xuất)</div>
      </div>
      {splitRows(CI_DIFF_LINES).map((row, index) => (
        <div key={index}>
          <div className="split-grid mono">
            <div className={`split-cell ${row.lk === "-" ? "del" : ""}`}>
              <button
                type="button"
                className="cln-btn"
                title={`Thêm ghi chú dòng ${row.l ?? row.r}`}
                onClick={() =>
                  dispatch({
                    type: "commentDraft",
                    draft: { source: "diff", file: CI_FILE, line: row.l ?? (row.r as number) },
                  })
                }
              >
                {row.l ?? ""}
              </button>
              <span>
                <Hl src={row.lt} lang="yml" />
              </span>
            </div>
            <div className={`split-cell ${row.rk === "+" ? "add" : ""}`}>
              <button
                type="button"
                className="cln-btn"
                title={`Thêm ghi chú dòng ${row.r ?? row.l}`}
                onClick={() =>
                  dispatch({
                    type: "commentDraft",
                    draft: { source: "diff", file: CI_FILE, line: row.r ?? (row.l as number) },
                  })
                }
              >
                {row.r ?? ""}
              </button>
              <span>
                <Hl src={row.rt} lang="yml" />
              </span>
            </div>
          </div>
          <CommentCards
            source="diff"
            file={CI_FILE}
            line={row.r ?? (row.l as number)}
            draft={state.commentDraft}
          />
        </div>
      ))}
    </>
  );
}

function splitRows(lines: DiffLine[]): SplitRow[] {
  const rows: SplitRow[] = [];
  for (let index = 0; index < lines.length; index += 1) {
    const cur = lines[index];
    const next = lines[index + 1];
    if (cur.k === "-" && next?.k === "+") {
      rows.push({ l: cur.n, lt: cur.t, lk: "-", r: next.n, rt: next.t, rk: "+" });
      index += 1;
    } else if (cur.k === "+") {
      rows.push({ l: null, lt: "", lk: " ", r: cur.n, rt: cur.t, rk: "+" });
    } else if (cur.k === "-") {
      rows.push({ l: cur.n, lt: cur.t, lk: "-", r: null, rt: "", rk: " " });
    } else {
      rows.push({ l: cur.n, lt: cur.t, lk: " ", r: cur.n, rt: cur.t, rk: " " });
    }
  }
  return rows;
}

function CommentCards({
  source,
  file,
  line,
  draft,
}: {
  source: "diff" | "file";
  file: string;
  line: number;
  draft: CommentDraft;
}) {
  const { state, dispatch } = useStore();
  const existing = state.lineComments.filter(
    (item) => item.source === source && item.file === file && item.line === line,
  );
  const editing =
    draft !== null && draft.source === source && draft.file === file && draft.line === line;

  if (existing.length === 0 && !editing) {
    return null;
  }
  return (
    <>
      {existing.map((item) => (
        <div
          key={item.id}
          className="mx-3 my-1 flex items-start gap-2 rounded-lg border border-pending bg-surface px-3 py-1.5 text-[12px]"
        >
          <span className="flex-1">{item.text}</span>
          <button
            type="button"
            className="text-[13px] leading-none text-faint hover:text-danger"
            onClick={() => dispatch({ type: "commentRemove", id: item.id })}
          >
            ×
          </button>
        </div>
      ))}
      {editing ? <CommentInput line={line} /> : null}
    </>
  );
}

function CommentInput({ line }: { line: number }) {
  const { dispatch } = useStore();
  const [text, setText] = useState("");
  const save = () => {
    dispatch({ type: "comment", text });
    setText("");
  };
  return (
    <div className="mx-3 my-1.5 flex items-center gap-2 rounded-lg border border-accent bg-surface p-2">
      <input
        autoFocus
        value={text}
        onChange={(event) => setText(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Enter") {
            save();
          } else if (event.key === "Escape") {
            event.stopPropagation();
            dispatch({ type: "commentDraft", draft: null });
          }
        }}
        placeholder={`Ghi chú cho dòng ${line}…`}
        className="h-7 min-w-0 flex-1 rounded border border-line bg-surface2 px-2 text-[12px] text-ink outline-none"
      />
      <button
        type="button"
        className="h-7 rounded border border-line px-2 text-[11.5px] text-dim"
        onClick={() => dispatch({ type: "commentDraft", draft: null })}
      >
        Hủy
      </button>
      <button
        type="button"
        className={`${PRIMARY} h-7 px-2.5 text-[11.5px]`}
        onClick={save}
      >
        Lưu ghi chú
      </button>
    </div>
  );
}

function LeaseTab() {
  const { state, dispatch } = useStore();
  const units = state.dagUnits;
  return (
    <>
      <PaneTitle>Lease &amp; đơn vị đang chọn</PaneTitle>
      <div className="mb-4 space-y-2.5">
        {units.map((unit) => (
          <button
            key={unit.id}
            type="button"
            onClick={() => dispatch({ type: "unit", id: unit.id })}
            className={`${CARD} w-full p-3 text-left ${
              unit.id === state.selectedUnitId ? "border-accent" : "border-line"
            }`}
          >
            <div className="mb-1 flex items-center justify-between">
              <span className="mono text-[13px] font-semibold">{unit.id}</span>
              <span className="mono text-[11px] text-dim">{unit.leaseOwner}</span>
            </div>
            <div className="text-[12.5px]">{unit.title}</div>
          </button>
        ))}
      </div>
      <LeaseFacts />
    </>
  );
}

function LeaseFacts() {
  const { state } = useStore();
  const unit =
    state.dagUnits.find((item) => item.id === state.selectedUnitId) ?? state.dagUnits[0];
  const card = HANDOFF_CARDS[unit.id];
  return (
    <div className="mono space-y-1 rounded-xl border border-line bg-surface2 p-4 text-[12px] text-dim">
      <div>unit: {unit.id}</div>
      <div>target_cli: {unit.cli}</div>
      <div>wave: {unit.wave}</div>
      <div>lease: {unit.leaseOwner}</div>
      <div>status: {unit.status}</div>
      <div>plan_revision: {TEAM_PLAN.revision}</div>
      <div>card_id: {card?.card_id ?? "chưa phát hành"}</div>
      <div>jail: {card?.jail ?? "enforced"}</div>
      <div>egress: {card?.egress ?? "sidecar-resolved"}</div>
    </div>
  );
}

function WireTab() {
  return (
    <>
      <PaneTitle>Wire · handoff.ndjson</PaneTitle>
      <p className="mb-3 text-[12px] text-dim">
        {WIRES.length} khung sự kiện nguyên văn, một khung một dòng NDJSON, đúng kiểu đã sinh ra{" "}
        <span className="mono">desktop/src/protocol.ts</span>.
      </p>
      <div className="space-y-2.5">
        {WIRES.map((row) => (
          <div key={row.seq} className="rounded-xl border border-line bg-surface2 p-3">
            <div className="mono mb-1.5 flex items-center gap-2 text-[11.5px]">
              <span className="text-faint">seq {row.seq}</span>
              <span className="rounded border border-line px-1.5 py-0.5 text-ok">{row.kind}</span>
              <span className="truncate text-faint">{row.label}</span>
            </div>
            <pre className="mono m-0 overflow-x-auto text-[11px] text-dim">
              <Hl src={JSON.stringify(row.frame, null, 2)} lang="json" />
            </pre>
          </div>
        ))}
      </div>
    </>
  );
}

function LawsTab() {
  return (
    <>
      <PaneTitle>xtask verify · verdict mới nhất</PaneTitle>
      <div className="mono space-y-1 overflow-x-auto rounded-xl border border-line bg-surface2 p-3.5 text-[12px]">
        {GATE_LINES.map((line, index) => (
          <div key={index} className={line.skip ? "text-faint" : line.ok ? "text-ok" : "text-danger"}>
            {line.t}
          </div>
        ))}
      </div>
      <p className="mt-3 text-[12.5px] text-dim">
        `cargo run -p xtask -- verify` in một dòng cho mỗi kiểm, rồi một dòng verdict duy nhất.
      </p>
    </>
  );
}

function CommentsFooter() {
  const { state, dispatch } = useStore();
  const modal = useModal();
  if (state.lineComments.length === 0) {
    return null;
  }
  const count = state.lineComments.length;
  return (
    <div className="flex flex-none flex-wrap items-center gap-2 border-t border-line bg-surface2 px-4 py-2.5">
      <span className="mono text-[12px] font-medium text-pending">● {count} ghi chú dòng</span>
      <div className="ml-auto flex items-center gap-1.5">
        <button
          type="button"
          className={`${BTN} h-7 px-2.5`}
          onClick={() =>
            modal.open(
              <>
                <h3 className="mb-3 text-[15px] font-semibold">
                  Danh sách ghi chú dòng ({count})
                </h3>
                <div className="max-h-[280px] space-y-2 overflow-y-auto">
                  {state.lineComments.map((item) => (
                    <div
                      key={item.id}
                      className="rounded-lg border border-line bg-surface2 p-2.5 text-[12.5px]"
                    >
                      <div className="mono mb-1 flex justify-between text-[11px]">
                        <span>
                          {item.file}:{item.line}
                        </span>
                        <button
                          type="button"
                          className="text-danger"
                          onClick={() => dispatch({ type: "commentRemove", id: item.id })}
                        >
                          ×
                        </button>
                      </div>
                      <div>{item.text}</div>
                    </div>
                  ))}
                </div>
                <ModalActions>
                  <button
                    type="button"
                    onClick={modal.close}
                    className={`${GHOST} h-8 border px-3 text-[12.5px]`}
                  >
                    Đóng
                  </button>
                </ModalActions>
              </>,
              "480px",
            )
          }
        >
          Xem danh sách
        </button>
        <button
          type="button"
          className={`${BTN} h-7 px-2.5`}
          onClick={() => dispatch({ type: "commentClear" })}
        >
          Xóa hết
        </button>
        <button
          type="button"
          className={`${PRIMARY} h-7 px-2.5 text-[11.5px]`}
          onClick={() => dispatch({ type: "commentRefs" })}
        >
          Gửi vào chat
        </button>
      </div>
    </div>
  );
}

type TreeNode = { name: string; path: string; dirs: Record<string, TreeNode>; files: string[] };

function buildTree(paths: string[], filter: string): TreeNode {
  const root: TreeNode = { name: "", path: "", dirs: {}, files: [] };
  const query = filter.trim().toLowerCase();
  for (const path of [...paths].sort()) {
    if (query !== "" && !path.toLowerCase().includes(query)) {
      continue;
    }
    const parts = path.split("/");
    let node = root;
    for (let index = 0; index < parts.length - 1; index += 1) {
      const dirPath = parts.slice(0, index + 1).join("/");
      node.dirs[parts[index]] ??= { name: parts[index], path: dirPath, dirs: {}, files: [] };
      node = node.dirs[parts[index]];
    }
    node.files.push(path);
  }
  return root;
}

function TreeNodes({
  node,
  depth,
  filtering,
}: {
  node: TreeNode;
  depth: number;
  filtering: boolean;
}) {
  const { state, dispatch } = useStore();
  const files = state.workspaces[state.activeWorkspaceId]?.files ?? {};
  return (
    <>
      {Object.values(node.dirs)
        .sort((a, b) => a.name.localeCompare(b.name))
        .map((dir) => {
          const open = filtering || state.expandedDirs.includes(dir.path);
          return (
            <div key={dir.path}>
              <button
                type="button"
                onClick={() => dispatch({ type: "dirToggle", path: dir.path })}
                className="flex w-full items-center gap-1.5 rounded-md py-1 pr-2 text-left text-[12.5px] text-dim transition-colors hover:bg-accent-soft"
                style={{ paddingLeft: depth * 12 + 8 }}
              >
                <Icon
                  id="i-chev"
                  size="xs"
                  className={`transition-transform ${open ? "rotate-90" : ""}`}
                />
                <Icon id={open ? "i-folder-open" : "i-folder"} size="s" className="text-pending" />
                <span className="truncate">{dir.name}</span>
              </button>
              {open ? <TreeNodes node={dir} depth={depth + 1} filtering={filtering} /> : null}
            </div>
          );
        })}
      {node.files.map((path) => {
        const info = files[path];
        const active = state.activeFilePath === path;
        return (
          <button
            key={path}
            type="button"
            onClick={() => dispatch({ type: "openFile", path })}
            className={`flex w-full items-center gap-1.5 rounded-md py-1 pr-2 text-left text-[12.5px] transition-colors ${
              active ? "bg-accent-soft font-semibold text-ink" : "text-dim hover:bg-accent-soft"
            }`}
            style={{ paddingLeft: depth * 12 + 22 }}
          >
            <Icon
              id={info?.blocked ? "i-lock" : "i-file"}
              size="xs"
              className={info?.blocked ? "text-danger" : active ? "text-accent" : "text-faint"}
            />
            <span className="mono truncate text-[12px]">{path.split("/").pop()}</span>
            {info?.status ? (
              <span
                className={`mono ml-auto text-[10.5px] font-semibold ${
                  info.status === "M" ? "text-pending" : "text-ok"
                }`}
              >
                {info.status}
              </span>
            ) : null}
          </button>
        );
      })}
    </>
  );
}

function ContentSearch({ query }: { query: string }) {
  const { state, dispatch } = useStore();
  const files = state.workspaces[state.activeWorkspaceId]?.files ?? {};
  const q = query.trim().toLowerCase();
  if (q === "") {
    return <div className="p-3 text-center text-[12px] text-faint">Gõ từ khóa để tìm trong nội dung tệp…</div>;
  }
  const groups: { path: string; hits: { line: number; text: string }[] }[] = [];
  let blocked = 0;
  for (const [path, info] of Object.entries(files)) {
    if (info.blocked) {
      blocked += 1;
      continue;
    }
    const hits = info.content
      .split("\n")
      .map((text, index) => ({ line: index + 1, text }))
      .filter((row) => row.text.toLowerCase().includes(q));
    if (hits.length > 0) {
      groups.push({ path, hits });
    }
  }
  return (
    <>
      {blocked > 0 ? (
        <div className="mb-1 flex items-center gap-1 rounded bg-danger-soft px-2 py-1 text-[11px] text-danger">
          <Icon id="i-lock" size="xs" />
          {blocked} tệp bị chặn bởi jail
        </div>
      ) : null}
      {groups.length === 0 ? (
        <div className="p-3 text-center text-[12px] text-faint">Không tìm thấy kết quả.</div>
      ) : (
        groups.map((group) => (
          <div key={group.path} className="mb-2">
            <div className="mono flex items-center justify-between px-2 py-1 text-[11.5px] font-medium text-ink">
              <span className="truncate">{group.path}</span>
              <span className="rounded-full bg-surface2 px-1.5 text-[10.5px] text-faint">
                {group.hits.length}
              </span>
            </div>
            {group.hits.slice(0, 6).map((hit) => (
              <button
                key={hit.line}
                type="button"
                className="mono flex w-full gap-2 truncate rounded px-2 py-1 text-left text-[11px] text-dim hover:bg-accent-soft"
                onClick={() =>
                  dispatch({ type: "openFile", path: group.path, line: hit.line })
                }
              >
                <span className="flex-none text-faint">{hit.line}</span>
                <span className="truncate">{hit.text.trim()}</span>
              </button>
            ))}
          </div>
        ))
      )}
    </>
  );
}

function FilesTab() {
  const { state, dispatch } = useStore();
  const workspace = state.workspaces[state.activeWorkspaceId];
  const files: Record<string, FileEntry> = workspace?.files ?? {};
  const paths = Object.keys(files);
  const path = paths.includes(state.activeFilePath) ? state.activeFilePath : (paths[0] ?? "");
  const info: FileEntry = files[path] ?? { status: null, content: "" };
  const lines = info.content === "" ? [] : info.content.split("\n");
  const modSet = new Set(info.modLines ?? []);
  const lang = langOf(path);
  const isContent = state.explorerMode === "content";
  const filtering = state.fileFilter.trim() !== "";

  return (
    <div className="explorer-split">
      <aside className={`explorer-tree ${state.treeCollapsed ? "is-collapsed" : ""}`}>
        <div className="flex-none space-y-2 border-b border-line p-2.5">
          <Seg
            value={state.explorerMode}
            options={[
              ["name", "Tên tệp"],
              ["content", "Nội dung"],
            ]}
            onChange={(mode) => dispatch({ type: "explorerMode", mode })}
            wrap="grid grid-cols-2 gap-0.5 rounded-lg border border-line bg-surface2 p-0.5 text-[11.5px]"
            item="h-6 rounded font-medium"
            active="bg-surface text-ink shadow-[0_1px_2px_rgb(0_0_0/0.12)]"
          />
          <input
            value={state.fileFilter}
            onChange={(event) => dispatch({ type: "fileFilter", text: event.target.value })}
            placeholder={isContent ? "Tìm nội dung code…" : "Tìm trong tệp…"}
            className="h-7 w-full rounded-lg border border-line bg-surface2 px-2.5 text-[12px] text-ink outline-none"
          />
        </div>
        <div className="min-h-0 flex-1 space-y-0.5 overflow-y-auto p-1.5">
          {isContent ? (
            <ContentSearch query={state.fileFilter} />
          ) : (
            <TreeNodes
              node={buildTree(paths, state.fileFilter)}
              depth={0}
              filtering={filtering}
            />
          )}
        </div>
        <div className="flex flex-none items-center gap-1 border-t border-line p-2.5 text-[11px] text-faint">
          <Icon id="i-lock" size="xs" />
          <span className="truncate">read-only · workspace jail</span>
        </div>
      </aside>

      <div className="flex min-w-0 flex-1 flex-col overflow-hidden" style={{ background: "var(--color-bg)" }}>
        <div className="flex flex-none items-center gap-1 overflow-x-auto border-b border-line bg-surface px-2 py-1.5">
          <button
            type="button"
            title="Ẩn/hiện cây thư mục"
            className="mr-1 grid h-6 w-6 flex-none place-items-center rounded border border-line bg-surface2 text-dim"
            onClick={() => dispatch({ type: "treeCollapse" })}
          >
            <Icon id="i-sidebar" size="xs" />
          </button>
          {state.openFileTabs.map((tab) => {
            const active = tab === path;
            return (
              <div
                key={tab}
                className={`mono inline-flex h-6 flex-none items-center gap-1 rounded-md border pl-2 pr-1 text-[11.5px] ${
                  active
                    ? "border-accent bg-accent-soft text-ink"
                    : "border-line bg-surface2 text-dim"
                }`}
              >
                <button
                  type="button"
                  className="max-w-[120px] truncate"
                  onClick={() => dispatch({ type: "openFile", path: tab })}
                >
                  {tab.split("/").pop()}
                </button>
                <button
                  type="button"
                  className="px-0.5 hover:text-danger"
                  aria-label={`Đóng ${tab}`}
                  onClick={() => dispatch({ type: "closeFile", path: tab })}
                >
                  ×
                </button>
              </div>
            );
          })}
        </div>

        <div className="flex flex-none flex-wrap items-center gap-2 border-b border-line bg-surface px-3 py-1.5">
          <div className="mono min-w-0 flex-1 truncate text-[11.5px] text-dim">
            {workspace?.name} / <strong className="text-ink">{path}</strong>{" "}
            <span className="ml-1.5 text-faint">
              {info.blocked
                ? "bị chặn"
                : `${lines.length} dòng · ${fmtBytes(byteLength(info.content))}`}
            </span>
          </div>
          <div className="flex flex-none items-center gap-1.5">
            <button
              type="button"
              className={`${BTN} flex h-6 items-center gap-1 px-2`}
              onClick={() => {
                dispatch({ type: "chipAdd", path });
                dispatch({ type: "toast", message: `Đã đính ${path} vào ô chat.` });
              }}
            >
              <Icon id="i-paperclip" size="xs" /> Đính
            </button>
            <button
              type="button"
              disabled={path !== CI_FILE}
              className={`${BTN} h-6 px-2 disabled:opacity-35`}
              onClick={() => dispatch({ type: "drawer", open: true, tab: "diff" })}
            >
              Diff
            </button>
            <button
              type="button"
              disabled={info.blocked}
              className={`${BTN} h-6 px-2 disabled:opacity-35`}
              onClick={async () => {
                const ok = await copyText(info.content);
                dispatch({
                  type: "toast",
                  message: ok ? "Đã sao chép nội dung tệp." : "Trình duyệt chặn clipboard.",
                });
              }}
            >
              Sao chép
            </button>
          </div>
        </div>

        <div className="mono min-h-0 flex-1 overflow-auto py-2">
          {info.blocked ? (
            <div className="mx-6 my-6 max-w-md rounded-2xl border border-danger bg-surface p-6 text-center">
              <div className="mx-auto mb-3 grid h-11 w-11 place-items-center rounded-full bg-danger-soft text-danger">
                <Icon id="i-lock" />
              </div>
              <div className="mb-1.5 text-[14px] font-semibold">
                Bị chặn bởi workspace jail
              </div>
              <p className="m-0 text-[13px] text-dim">
                Tệp nhạy cảm nằm trong danh sách cấm đọc (secret deny-list).
              </p>
            </div>
          ) : (
            lines.map((text, index) => {
              const lineNo = index + 1;
              const hit =
                state.highlightLine?.path === path && state.highlightLine.line === lineNo;
              return (
                <div key={lineNo}>
                  <div
                    className={`cline ${modSet.has(lineNo) ? "mod" : ""} ${
                      hit ? "pulse-hit" : ""
                    }`}
                  >
                    <button
                      type="button"
                      className="cln-btn"
                      title={`Thêm ghi chú dòng ${lineNo}`}
                      onClick={() =>
                        dispatch({
                          type: "commentDraft",
                          draft: { source: "file", file: path, line: lineNo },
                        })
                      }
                    >
                      {lineNo}
                    </button>
                    <span>
                      <Hl src={text} lang={lang} />
                    </span>
                  </div>
                  <CommentCards
                    source="file"
                    file={path}
                    line={lineNo}
                    draft={state.commentDraft}
                  />
                </div>
              );
            })
          )}
        </div>
      </div>
    </div>
  );
}
