import type { Frame, HandoffCard, HandoffObject, TeamPlanDag } from "../protocol";

export type FileStatus = "A" | "M" | null;

export type FileEntry = {
  status: FileStatus;
  modLines?: number[];
  blocked?: boolean;
  content: string;
};

export type Workspace = {
  id: string;
  name: string;
  branch: string;
  ignored: string;
  files: Record<string, FileEntry>;
};

export type ChatMessage = {
  who: "user" | "assistant";
  text: string;
};

export type PatchState = "pending" | "applied" | "denied";

export type Session = {
  id: string;
  title: string;
  empty: boolean;
  ctxPct: number;
  msgs: ChatMessage[];
  patch?: PatchState;
};

export type RoomMessage = {
  who: EmployeeKey;
  at: string;
  text: string;
  card?: boolean;
};

export type Room = {
  id: string;
  name: string;
  revision: string;
  empty: boolean;
  replayStep: number;
  messages: RoomMessage[];
};

export type UnitStatus = "done" | "doing" | "pending" | "blocked";
export type BoardColumn = "doing" | "need" | "review" | "ready";

export type DagUnit = {
  id: string;
  title: string;
  cli: Backend;
  wave: number;
  status: UnitStatus;
  col: BoardColumn;
  leaseOwner: string;
  scope: string[];
  logs: string[];
};

export type Provider = {
  name: string;
  model: string;
  price: string;
  note: string;
  local: boolean;
};

export type McpPreset = {
  id: string;
  name: string;
  note: string;
  on: boolean;
  warn?: boolean;
};

export type AgentRow = {
  name: string;
  kind: "ACP" | "non-ACP";
  status: string;
};

export type EmployeeKey = "felinum" | "opencode" | "codex" | "kilo";

/// A backend name on a card is a plain string on the wire; the UI only ever shows the four it knows.
export type Backend = EmployeeKey;

export type Employee = {
  key: EmployeeKey;
  mono: string;
  name: string;
  role: string;
  online: boolean;
  lease: string;
  note: string;
};

export type DiffLine = { n: number; k: " " | "+" | "-"; t: string };

export type GateLine = { t: string; ok: boolean; skip?: boolean };

export type SlashCommand = { cmd: string; desc: string };

/// One line of the Wire tab: a frame exactly as the sidecar would write it, plus the label the
/// pane shows next to it. `frame` is a wire type, so the tab cannot drift from the contract.
export type WireRow = {
  seq: number;
  kind: string;
  label: string;
  frame: Frame<HandoffObject>;
};

export const WORKSPACES: Record<string, Workspace> = {
  felinum: {
    id: "felinum",
    name: "felinum",
    branch: "feat/desktop-clone",
    ignored: ".git/, target/, node_modules/",
    files: {
      "Cargo.toml": {
        status: null,
        content: `[workspace]
resolver = "2"
members = ["protocol", "xtask"]

[workspace.package]
version = "0.7.6"
edition = "2024"
rust-version = "1.88"
license = "SEE LICENSE IN LICENSE"`,
      },
      "AGENTS.md": {
        status: null,
        content: `# AGENTS.md

- Mọi thao tác đọc/ghi tệp đi qua \`tool-runtime\` workspace jail.
- Không đọc \`.env\`, khóa SSH hay tệp trong deny-list.
- Giữ single-writer lease ở chế độ Team.
- Chạy \`cargo run -p xtask -- verify\` trước khi mở PR.`,
      },
      ".github/workflows/ci.yml": {
        status: "M",
        modLines: [77],
        content: `name: CI

on:
  push:
    branches: ["main"]
  pull_request:

jobs:
  verify:
    runs-on: ubuntu-24.04
    steps:
      - uses: actions/checkout@v4
      - run: cargo run -p xtask -- verify
      - name: Gate logs
        if: failure()
        uses: actions/upload-artifact@v4
        with:
          name: verify-logs
          path: xtask/out/
          if-no-files-found: warn
          retention-days: 14`,
      },
      "protocol/src/event.rs": {
        status: "A",
        content: `//! The NDJSON event the sidecar writes while a turn runs.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    TextDelta { turn_id: String, text: String },
    ToolCall { turn_id: String, call_id: String, tool: String, args: Value },
}`,
      },
      "xtask/src/laws.rs": {
        status: null,
        content: `//! Machine laws of this repository (#1-#14).
pub const SCAN_TREES: &[&str] = &[
    "protocol/src",
    "xtask/src",
    "desktop/src-tauri/src",
];

pub fn egress_allowed(mode: EgressMode, host: &str) -> bool {
    match mode {
        EgressMode::Allowlisted => matches!(host, "api.openai.com" | "api.anthropic.com"),
        EgressMode::ProviderManaged => true,
    }
}`,
      },
      "runtime/src/team/mod.rs": {
        status: "A",
        content: `//! Single-writer lease gate for multi-agent Team rooms.
pub struct LeaseEntry {
    pub id: String,
    pub unit_id: String,
    pub mode: LeaseMode,
    pub paths: Vec<String>,
}

pub fn can_grant(active: &[LeaseEntry], requested: LeaseMode) -> bool {
    if requested == LeaseMode::Read {
        return true;
    }
    !active.iter().any(|l| l.mode == LeaseMode::Write)
}`,
      },
      "supervisor/src/lib.rs": {
        status: null,
        content: `//! Process supervisor for ACP external agents.
pub struct Caps {
    pub turn_cap: u32,
    pub timeout_ms: u64,
    pub retry_budget: u8,
}`,
      },
      "desktop/src/protocol.ts": {
        status: "A",
        content: `// Generated by \`cargo run -p xtask -- ts-types\`. Change protocol/src/*.rs instead of editing this file.
export type Frame<T> = { v: number } & T;`,
      },
      ".env": {
        status: null,
        blocked: true,
        content: "",
      },
    },
  },
  codinum: {
    id: "codinum",
    name: "codinum",
    branch: "main",
    ignored: ".git/, build/",
    files: {
      "README.md": { status: null, content: "# codinum\n\nWorkspace thứ hai cho mock." },
    },
  },
  tempinum: {
    id: "tempinum",
    name: "tempinum",
    branch: "main",
    ignored: ".git/, .venv/",
    files: {
      "README.md": { status: null, content: "# tempinum\n\nPhòng tạm, không Supabase." },
    },
  },
};

/// The handoff objects the Team panes show. These are the wire shapes, not a UI model: the same
/// `HandoffCard` the sidecar will put on NDJSON in a later row.
export const PLAN_REVISION = "8f3a91c2";

export const TEAM_PLAN: TeamPlanDag = {
  plan_id: "plan-ci-logs",
  revision: PLAN_REVISION,
  units: [
    { unit_id: "u1", objective: "Khoanh vùng bước upload log trong ci.yml", depends_on: [], scope: { write: [], read: [".github/workflows/ci.yml"] } },
    { unit_id: "u2", objective: "Sửa path artifact thành verify-*/*.log", depends_on: ["u1"], scope: { write: [".github/workflows/ci.yml"], read: [] } },
    { unit_id: "u3", objective: "Rà soát bản vá ở chế độ chỉ đọc", depends_on: ["u2"], scope: { write: [], read: [".github/workflows/ci.yml", "xtask/src/laws.rs"] } },
    { unit_id: "u4", objective: "Chạy gate và ghi nhận verdict", depends_on: ["u3"], scope: { write: [], read: ["xtask/src/laws.rs"] } },
  ],
};

export const HANDOFF_CARDS: Record<string, HandoffCard> = {
  u2: {
    card_id: "card-u2",
    unit_id: "u2",
    plan_revision: PLAN_REVISION,
    backend: "opencode",
    lane: "external",
    jail: "non-enforced",
    egress: "provider-managed",
    scope: { write: [".github/workflows/ci.yml"], read: [".github/workflows/ci.yml"] },
    lease: { mode: "single_writer", paths: [".github/workflows/ci.yml"] },
    env_allowlist: ["HOME", "PATH"],
    cap: { seconds: 900, tokens: 60_000, credits: null },
  },
  u3: {
    card_id: "card-u3",
    unit_id: "u3",
    plan_revision: PLAN_REVISION,
    backend: "codex",
    lane: "external",
    jail: "non-enforced",
    egress: "provider-managed",
    scope: { write: [], read: [".github/workflows/ci.yml", "xtask/src/laws.rs"] },
    lease: { mode: "read_only", paths: [".github/workflows/ci.yml", "xtask/src/laws.rs"] },
    env_allowlist: ["HOME", "PATH"],
    cap: { seconds: 600, tokens: 30_000, credits: null },
  },
};

const CARD_U4: HandoffCard = {
  card_id: "card-u4",
  unit_id: "u4",
  plan_revision: PLAN_REVISION,
  backend: "felinum",
  lane: "native",
  jail: "enforced",
  egress: "sidecar-resolved",
  scope: { write: [], read: ["xtask/src/laws.rs"] },
  lease: { mode: "read_only", paths: ["xtask/src/laws.rs"] },
  env_allowlist: ["HOME", "PATH"],
  cap: { seconds: 300, tokens: null, credits: null },
};

export const WIRES: WireRow[] = [
  {
    seq: 1,
    kind: "team_plan",
    label: "plan-ci-logs · 4 đơn vị",
    frame: { v: 1, type: "team_plan", ...TEAM_PLAN },
  },
  {
    seq: 2,
    kind: "handoff_card",
    label: "card-u2 → opencode (single_writer ci.yml)",
    frame: { v: 1, type: "handoff_card", ...HANDOFF_CARDS.u2 },
  },
  {
    seq: 3,
    kind: "handoff_card",
    label: "card-u3 → codex (read_only, chờ u2 nhả lease)",
    frame: { v: 1, type: "handoff_card", ...HANDOFF_CARDS.u3 },
  },
  {
    seq: 4,
    kind: "handoff_card",
    label: "card-u4 → felinum (read gate)",
    frame: { v: 1, type: "handoff_card", ...CARD_U4 },
  },
];

export const SESSIONS: Record<string, Session[]> = {
  felinum: [
    { id: "s-new", title: "Phiên mới", empty: true, ctxPct: 4, msgs: [] },
    {
      id: "s-ci",
      title: "Thu gọn artifact verify-logs",
      empty: false,
      ctxPct: 78,
      patch: "pending",
      msgs: [
        {
          who: "user",
          text: "Mỗi lần CI đỏ là nó tải lên cả trăm MB chỉ để giữ vài file log. Thu gọn giúp mình bước `.github/workflows/ci.yml` nhé.",
        },
      ],
    },
  ],
  codinum: [{ id: "c-new", title: "Phiên mới", empty: true, ctxPct: 4, msgs: [] }],
  tempinum: [{ id: "t-new", title: "Phiên mới", empty: true, ctxPct: 4, msgs: [] }],
};

export const ROOMS: Record<string, Room> = {
  "ci-logs": {
    id: "ci-logs",
    name: "#ci-logs",
    revision: "rev 3 · 8f3a91c2",
    empty: false,
    replayStep: WIRES.length,
    messages: [
      {
        who: "felinum",
        at: "04:03",
        text: "Mình mở phòng #ci-logs (rev 3). @opencode xử lý u2 sửa bước upload log trong .github/workflows/ci.yml, @codex soát u3 sau khi xong.",
      },
      {
        who: "opencode",
        at: "04:03",
        text: "Nhận u2! Đã tách path: xtask/out/verify-*/*.log để không kéo theo target/. Kiểm tra chéo thêm ở xtask/src/laws.rs nhé.",
        card: true,
      },
      {
        who: "codex",
        at: "04:04",
        text: "Bản vá sạch. Lưu ý ở frame seq 3, card-u3 đang mang trạng thái handoff_denied nên mình chờ revision tiếp theo.",
      },
    ],
  },
};

export const DAG_UNITS: DagUnit[] = [
  {
    id: "u1",
    title: "Khoanh vùng ci.yml",
    cli: "felinum",
    wave: 1,
    status: "done",
    col: "ready",
    leaseOwner: "đã giải phóng",
    scope: [".github/workflows/ci.yml"],
    logs: [
      "[04:01] read_file .github/workflows/ci.yml (72-79)",
      "[04:01] phát hiện xtask/out/ nặng 588 MB",
    ],
  },
  {
    id: "u2",
    title: "Sửa upload log",
    cli: "opencode",
    wave: 2,
    status: "pending",
    col: "need",
    leaseOwner: "đang giữ (write)",
    scope: [".github/workflows/ci.yml"],
    logs: ["[04:03] tạo bản vá +1/-1 dòng 77", "[04:03] chờ bạn duyệt để ghi xuống đĩa"],
  },
  {
    id: "u3",
    title: "Review chỉ đọc",
    cli: "codex",
    wave: 3,
    status: "blocked",
    col: "review",
    leaseOwner: "chờ u2",
    scope: [".github/workflows/ci.yml", "xtask/src/laws.rs"],
    logs: [
      "[04:04] seq 3: handoff_denied (chưa nhả write lease)",
      "[04:04] đang chờ revision kế tiếp",
    ],
  },
  {
    id: "u4",
    title: "Kiểm tra gate",
    cli: "felinum",
    wave: 3,
    status: "doing",
    col: "doing",
    leaseOwner: "đang giữ (read)",
    scope: ["xtask/src/laws.rs"],
    logs: ["[04:04] #4, #5, #7, #13 PASS", "[04:04] #10, #14 SKIP (chưa DONE)"],
  },
];

export const BOARD_COLUMNS: { col: BoardColumn; label: string; dot: string }[] = [
  { col: "doing", label: "Đang làm", dot: "bg-accent" },
  { col: "need", label: "Chờ bạn", dot: "bg-pending" },
  { col: "review", label: "Đang soát", dot: "bg-opencode" },
  { col: "ready", label: "Sẵn sàng gộp", dot: "bg-ok" },
];

/// One literal class per backend so the Tailwind scanner keeps the token utilities in the bundle.
export const EMP_COLOR: Record<EmployeeKey, string> = {
  felinum: "text-native",
  opencode: "text-opencode",
  codex: "text-codex",
  kilo: "text-kilo",
};

export const EMPLOYEES: Employee[] = [
  {
    key: "felinum",
    mono: "FE",
    name: "felinum",
    role: "Điều phối",
    online: true,
    lease: "—",
    note: "Phát hành kế hoạch và nghiệm thu đơn vị.",
  },
  {
    key: "opencode",
    mono: "OC",
    name: "opencode",
    role: "Dev Rust",
    online: true,
    lease: "lease-u2 (write)",
    note: "Triển khai bản vá .github/workflows/ci.yml.",
  },
  {
    key: "codex",
    mono: "CX",
    name: "codex",
    role: "Reviewer",
    online: true,
    lease: "chờ u2 (seq 3 denied)",
    note: "Soát hợp đồng bàn giao chỉ đọc.",
  },
  {
    key: "kilo",
    mono: "KL",
    name: "kilo",
    role: "Hỗ trợ",
    online: false,
    lease: "—",
    note: "Sẵn sàng tham gia phòng mới.",
  },
];

export const PROVIDERS: Provider[] = [
  { name: "llama.cpp", model: "Qwen3-32b · llama.cpp", price: "free / local", note: "cục bộ trên máy", local: true },
  { name: "Ollama", model: "qwen2.5-coder:14b · Ollama", price: "free / local", note: "cục bộ qua localhost", local: true },
  { name: "OpenRouter", model: "deepseek-r1 · OpenRouter", price: "free / paid", note: "gateway dual model-id", local: false },
  { name: "Groq", model: "llama-3.3-70b · Groq", price: "free / paid", note: "tốc độ cao", local: false },
  { name: "Google AI Studio", model: "gemini-2.5-pro · Google", price: "free / paid", note: "1 ô secret", local: false },
  { name: "Anthropic", model: "claude-sonnet-4 · Anthropic", price: "paid", note: "1 ô secret", local: false },
  { name: "OpenAI", model: "gpt-4.1 · OpenAI", price: "paid", note: "1 ô secret", local: false },
  { name: "DeepSeek", model: "deepseek-v3 · DeepSeek", price: "paid", note: "1 ô secret", local: false },
  { name: "Z.ai", model: "glm-4.5 · Z.ai", price: "free / paid", note: "1 ô secret", local: false },
  { name: "Mistral", model: "codestral · Mistral", price: "free / paid", note: "tối ưu code", local: false },
  { name: "xAI", model: "grok-3-mini · xAI", price: "paid", note: "1 ô secret", local: false },
  { name: "Nara Router", model: "auto-fast · Nara Router", price: "no data", note: "gateway dual model-id", local: false },
  { name: "Together AI", model: "qwen3-coder · Together", price: "paid", note: "OpenAI-compatible", local: false },
];

export const MCP_PRESETS: McpPreset[] = [
  { id: "browser", name: "Duyệt web", note: "ngoài egress · chỉ Solo", on: false, warn: true },
  { id: "office", name: "Office", note: "đọc/ghi workspace", on: false },
  { id: "fetch", name: "Đọc web tĩnh", note: "qua egress gate", on: false },
  { id: "media", name: "Media & FFmpeg", note: "ngoài egress · chỉ Solo", on: false },
  { id: "blender", name: "Blender headless", note: "chỉ Solo", on: false },
];

export const AGENTS: AgentRow[] = [
  { name: "opencode", kind: "ACP", status: "Chưa kiểm tra" },
  { name: "codex", kind: "ACP", status: "Chưa kiểm tra" },
  { name: "claude-code", kind: "ACP", status: "Chưa kiểm tra" },
  { name: "kilo", kind: "ACP", status: "Chưa kiểm tra" },
  { name: "gemini-cli", kind: "ACP", status: "Chưa kiểm tra" },
  { name: "aider-acp", kind: "ACP", status: "Chưa kiểm tra" },
  { name: "Custom CLI preset", kind: "non-ACP", status: "Cần khai báo cờ spawn" },
];

export const CI_DIFF_LINES: DiffLine[] = [
  { n: 72, k: " ", t: "- name: Gate logs" },
  { n: 73, k: " ", t: "  if: failure()" },
  { n: 74, k: " ", t: "  uses: actions/upload-artifact@v4" },
  { n: 75, k: " ", t: "  with:" },
  { n: 76, k: " ", t: "    name: verify-logs" },
  { n: 77, k: "-", t: "    path: xtask/out/" },
  { n: 77, k: "+", t: "    path: xtask/out/verify-*/*.log" },
  { n: 78, k: " ", t: "    if-no-files-found: warn" },
  { n: 79, k: " ", t: "    retention-days: 14" },
];

export const GATE_LINES: GateLine[] = [
  { t: "  desktop-build                    PASS", ok: true },
  { t: "  wire-mirror                      PASS", ok: true },
  { t: "  law-4-python-free                PASS", ok: true },
  { t: "  law-5-registry-shape             PASS", ok: true },
  { t: "  law-8-panic-ratchet              PASS", ok: true },
  { t: "  law-14-dependency-licences       PASS", ok: true },
  { t: "  law-13-handoff-is-wire-data      PASS", ok: true },
  { t: "  law-13-handoff-is-wire-data-red-proof      PASS", ok: true },
  { t: "  law-12-palette-pin               PASS", ok: true },
  { t: "  law-12-palette-pin-red-proof     PASS", ok: true },
  { t: "  law-10-manifest-floors           SKIP (T008 chưa DONE)", ok: false, skip: true },
  { t: "  law-10-manifest-floors-red-proof PASS", ok: true },
  { t: "  secrets                          PASS", ok: true },
  { t: "  machine-paths                    PASS", ok: true },
  { t: "GATE: PASS (28 pass, 1 skip)", ok: true },
];

export const SLASH_COMMANDS: SlashCommand[] = [
  { cmd: "/diff", desc: "Mở ngăn Tệp & Diff ở tab Diff" },
  { cmd: "/files", desc: "Mở cây thư mục workspace" },
  { cmd: "/search", desc: "Tìm nội dung trong workspace" },
  { cmd: "/mcp", desc: "Mở Cài đặt → MCP" },
  { cmd: "/compact", desc: "Tóm tắt ngữ cảnh sang phiên mới" },
  { cmd: "/review", desc: "Chèn mẫu yêu cầu rà soát diff hiện tại" },
  { cmd: "/recall", desc: "Mở danh sách phiên gần đây" },
];

export const QUICK_PROMPTS: { label: string; prompt: string }[] = [
  {
    label: "Cấu trúc workspace",
    prompt: "Tóm tắt cấu trúc workspace hiện tại và chỉ ra các module chính.",
  },
  {
    label: "Xem lỗi ci.yml",
    prompt: "Kiểm tra bước upload artifact verify-logs trong .github/workflows/ci.yml",
  },
  { label: "Giải thích laws.rs", prompt: "Giải thích luật #10 và #14 trong xtask/src/laws.rs" },
];

export const STAGE_LABELS = [
  "Đang đọc cấu trúc workspace…",
  "Đang phân tích phụ thuộc & diff…",
  "Đang tổng hợp câu trả lời tiếng Việt…",
];
