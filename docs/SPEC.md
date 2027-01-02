# felinum-workspace — orchestrator multi-agent cho external coding-agent CLI (Rust monorepo, Linux-only)

**Edition:** `vibe` (`HOUSE_RULES_VIBE.md` v1.12) · **Profile:** `CLI / script` (sidecar Rust) + `UI app (web / desktop)` — phần desktop (`desktop/`) + `Library / package` · **Host / OS / Shell:** **Linux only** — Arch · zsh · GitHub Actions runner Linux · repo **public** trên GitHub · **Merge method:** squash · **Check command:** `cargo run -p xtask -- verify` · **Language:** docs, commit, PR, gate output tiếng Anh; mọi thứ user nhìn thấy + báo cáo owner tiếng Việt (§4) · **Commit attribution:** `Co-Authored-By` và mọi trailer ghi công AI **cấm**

Repo này độc lập: mọi path bên dưới là thứ **phải tạo ra**, không có code nào để tham chiếu. Số nào chưa có bằng chứng mang cờ `chưa đo` hoặc `chưa chốt / chờ owner`.

## §0 Sản phẩm là gì

Một orchestrator giữ plan, cấp lease, buộc mọi bàn giao đi qua một decision, rồi để agent CLI hãng khác làm việc thật. Sáu CLI nói ACP, ba cái đi preset wire riêng. Thiết kế ưu tiên: **bàn giao được kiểm chứng > tự làm**. Lane native là cổng áp dụng/kiểm chứng của lease.

| Promise | Phạm vi | Nội dung |
|---|---|---|
| 1. Không bàn giao thiếu decision | toàn sản phẩm | HandoffCard là **wire type**, không phải prompt text. Phê duyệt gom ở cấp plan/DAG. |
| 2. Secret không qua cầu khi chưa được phép | toàn sản phẩm | Child nhận env allowlist, không nhận env của cha. Không hứa chặn CLI ngoài tự đọc file. |
| 3. Mọi path ở trong workspace | native lane | Resolve symlink, jail về root. External lane: card ghi `jail: non-enforced`. |
| 4. Remote egress fail-closed | native lane | resolve-once (§5). External lane: card ghi `egress: provider-managed`. |

Hai promise native-only phải nói đúng như vậy ngay ở README. Gọi lane external là "degraded mode" là sai.

## §1 Stack và pin

Rust monorepo + Tauri 2 + React 19. Linux only: không build, không CI, không đường hỗ trợ Windows/macOS. Không Python trong runtime. Node chỉ tồn tại vì `desktop/` và vào cuộc từ **T006** (row clone UI), không chờ tới dãy nối wire thật.

| Crate | `rust-version` | Ghi chú |
|---|---|---|
| `provider-plane` | 1.85 | **chưa đo** — đo từ `Cargo.lock` root khi crate hạ |
| `process-tree` | 1.88 | **đã đo ở T010** — graph chỉ đòi `1.65` (`libc` 0.2.192); khai `1.88` để một floor duy nhất phủ toàn workspace |
| `supervisor` | 1.88 | **đã đo ở T010** — path dep `process-tree` đòi `1.88`, manifest khai đúng số đó |
| `protocol` | 1.88 | **đã đo ở T008** — graph đòi 1.85 (`indexmap` 2.15.0, `hashbrown` 0.17.2), manifest khai 1.88 |
| `runtime`, `tool-runtime` | 1.88 | **chưa đo** — ceiling do graph đặt |
| `xtask` | 1.88 | **đã đo ở T008** — graph đòi 1.88 chính từ path dep `protocol`: nâng floor của `protocol` lên 1.89 là `xtask` đỏ |
| `fuzz` | 1.88 | **chưa đo** — không dependency crates.io riêng, chỉ path dep vào crate bị fuzz; crate duy nhất khai báo không dep ngoài |
| `desktop/src-tauri` | 1.94 | **chưa đo** — đo khi crate tồn tại |

**Deps Rust** (mỗi cái cần "yes" tường minh trong `AGENTS.md`): `serde`, `serde_json` (`preserve_order`), `libc`, `rusqlite` (bundled), `rustls` (+`ring`), `webpki-roots`, `regex`, `rayon`, `ignore`, `globset`, `zip`, `quick-xml`, `notify`, `keyring` (Secret Service), `tauri`, `tauri-plugin-dialog`, `tauri-plugin-single-instance`. Không `windows-sys`.

**Frontend:** runtime `@tauri-apps/api`, `react`, `react-dom`, `mammoth`, `prismjs`, `xlsx`; dev-only `vite`, `@vitejs/plugin-react`, `tailwindcss`, `@tailwindcss/vite`, `vitest`, `jsdom`, `@testing-library/react`, `typescript`, `@types/*`, `@tauri-apps/cli`. React 19 + TS + Vite + **Tailwind v4, một stylesheet duy nhất**.

**Prereq theo distro:** Tauri 2 Linux — Arch `webkit2gtk-4.1 libsoup3 gtk3 pkgconf`; Debian/Ubuntu `libwebkit2gtk-4.1-dev libjavascriptcoregtk-4.1-dev libsoup-3.0-dev libgtk-3-dev libglib2.0-dev`. Hai distro là hai hình thái tên dependency CI phải cover, không phải hai sản phẩm. Không có yêu cầu model nào để bắt đầu: cái cần là một external agent CLI đã sign-in.

## §2 Cấu trúc thư mục (workspace)

Repo là một cargo workspace **và hơn thế nữa**: root chứa cả những thứ không phải crate — MCP server, skill pack, và những gì chưa gọi tên được. Crate nào cần chạm chúng thì nhận đường dẫn qua env/flag, không hard-code.

```
Cargo.toml        [workspace] members = mọi crate + xtask
Cargo.lock        MỘT lockfile duy nhất ở root
protocol/         event types, NDJSON, HandoffCard + TeamPlanDag, golden-byte parity
tool-runtime/     sandboxed tools, TOOLS_JSON catalog, office writers, acceptance runner
provider-plane/   targets, adapters, catalog, router, egress gate, HTTP+rustls transport
runtime/          sidecar loop, serve, repl, turn engine, host, orchestrator (src/team/),
                  ACP client (src/acp/), SKILL.md loader, bin/felinum-sidecar
supervisor/       spawn/stop ladder, instance + workspace locks, platform/ (adapter Linux)
process-tree/     process-group adapter mà mọi spawn delegate tới
fuzz/             untrusted-input harness (dep nội bộ, std không đủ để fuzz parser)
xtask/            Rust gate: machine laws, sidecar builder, wire-corpus re-record
desktop/          Tauri host (src-tauri/) + React frontend (src/)
mcp/              MCP server ngoài crate — mỗi server một thư mục, mcp/mcp.json là manifest
skills/           skill pack ngoài crate — skills/<pack>/<name>/SKILL.md, tier "pack" của loader
fixtures/         protocol goldens + per-backend wire captures có MANIFEST.json
bench/            delegated & native arms, descriptor-owned grader, một baseline, ACP wire tap
tools/            prompt_pin.txt, theme_pin.txt, platform_test_counts.txt
docs/ · docs/tasks/ · docs/adr/ · dev.sh (POSIX sh) · .github/workflows/
```

`mcp/` và `skills/` **không nằm trong `[workspace] members`** — chúng là tài sản của repo, không phải crate Rust. `mcp/` có lockfile và build riêng của từng server; `skills/` chỉ là text (`SKILL.md` + resource). Crate đọc chúng qua đường dẫn tương đối root hoặc env (`FELINUM_SKILLS_DIR`, `FELINUM_MCP_MANIFEST`), mặc định trỏ vào hai thư mục đó trong repo. **Thư mục top-level mới cần "yes" tường minh của owner** ghi vào `AGENTS.md`; thêm crate vào `members` thì cần yes kèm licence check (law #14).

Folder mới sinh ra cùng **file thật đầu tiên** nằm trong nó. Không `.gitkeep`.

**Bất biến:** `desktop/src` không bao giờ chạm filesystem, shell hay secrets — chỉ Tauri commands + NDJSON contract. OS primitive chỉ sống trong `supervisor/src/platform/` hoặc `process-tree/`. **Cây quét của law #1 là danh sách đóng trong `laws.rs`, không phải glob:** `protocol/src` · `tool-runtime/src` · `provider-plane/src` · `runtime/src` · `supervisor/src` · `process-tree/src` · `xtask/src` · `desktop/src-tauri/src` · `fuzz/src`. Danh sách đóng phải sửa trong **cùng commit** hạ một crate Rust mới — `desktop/src-tauri/src` ở trong nó chính vì T032 viết Rust thật vào đó; thiếu một cây là law #1 mù đúng chỗ đó, và law #1 hai chiều đo cả hai hướng nên lệch List ↔ crate trên đĩa tự đỏ. **Loại tường minh:** `mcp/**` (server ngoài crate, có thể là Python hoặc Rust với deps media riêng), `skills/**` (chỉ text), `bench/**` (grader + dữ liệu), `desktop/src` (TypeScript, không phải Rust). Luật "`*/src` tự động trong scope" mà giữ nguyên nghĩa glob thì `mcp/media/src` bị quét và làm đỏ law #1/#4 vì những thứ đứng ngoài lane Rust — danh sách đóng ở trên tồn tại chính để chặn chuyện đó. Mỗi row `OS_ALLOWED` là debt được ghi, không phải design. `#[cfg(target_os = "windows")]` hay `#[cfg(target_os = "macos")]` lọt vào tree → law #1 đỏ.

**Đồ thị phụ thuộc giữa các crate — hướng duy nhất được phép, khai rõ để khỏi suy từ sơ đồ thụt lề:**

| Crate | Phụ thuộc nội bộ | Lý do |
|---|---|---|
| `process-tree` | **không gì** — lá thuần | adapter process-group, mọi spawn delegate tới nó |
| `protocol` | **không gì** — lá thuần | types + NDJSON + HandoffCard/TeamPlanDag + goldens; **không** async runtime, không TLS, không fs |
| `supervisor` | `process-tree` | spawn/stop ladder, locks, env allowlist; **không** được phụ thuộc ngược lên `runtime` |
| `tool-runtime` | `protocol` + `process-tree` | `run_command` và acceptance runner cũng spawn con |
| `provider-plane` | `protocol` | transport + egress gate riêng, không kéo tool plane |
| `runtime` | `protocol` + `tool-runtime` + `provider-plane` + `supervisor` + `process-tree` | tầng lắp ráp cuối: sidecar, turn engine, `src/team/`, ACP client |
| `xtask` | mọi crate (chỉ build/verify) | dev-only — dependency của nó **không** được chảy vào sidecar shipped |
| `desktop/src-tauri` | `protocol` (wire types) qua path dep, không qua `runtime` | giữ Tauri host cách ly khỏi turn engine |
| `fuzz` | crate bị fuzz qua **path dep**; không dependency crates.io nào mới | đứng ngoài `MSRV_CRATES` + `PANIC_TREES` |

**Feature unification là rủi ro thật của workspace:** `cargo test --workspace` gộp feature của `runtime`/`xtask` vào lúc build `protocol` và `tool-runtime`, nên một run xanh không chứng minh `protocol` vẫn nhẹ. Gate vì thế chạy kiểm **per-crate** (`cargo test -p <crate>` đã là khuôn ở §4) và `protocol` phải qua thêm `cargo check -p protocol` **riêng**, trong đó `rusqlite`, `rustls`, `rayon`, `notify` **không được xuất hiện** trong tree của nó — `cargo tree -p protocol -e features` in vào log là bằng chứng.

**Chạy:** `./dev.sh` build sidecar rồi `tauri dev`. App tìm `felinum-sidecar` cạnh executable, hoặc qua `FELINUM_AGENT_BIN`; thiếu cả hai là error, không silent fallback. One process per machine.

## §3 Quy trình

Shape block bảy dòng trong `AGENTS.md` (Edition · Profile · Host / OS / Shell · Merge method · Check command · Language · Commit attribution), nhánh `<type>/tNNN-<slug>` (chữ `t` thường theo house), commit message, registry và cách đóng row, task doc (tuỳ chọn — vibe chỉ đòi cho việc nhiều bước), gate chỉ báo cáo (`PASS` / `FAIL` / `SKIP (reason)`), exit code không phải verdict, đỏ trước xanh sau, clean clone, comment, secret, dependency, rollback, trang đầu repo, PR summary bốn mục, ngôn ngữ docs-English/UI-Vietnamese, Linux-only: hết thảy nằm ở `docs/HOUSE_RULES.md` (bản gốc `notes/HOUSE_RULES_VIBE.md` v1.12, luật L02–L21 + L24-lite + L25; L01, L22, L23 bị bỏ nên note không trích), chép nguyên văn vào repo và không sửa ở phía repo (L08, L24-lite).

Repo này khác luật chung ở ba chỗ, mỗi chỗ đã nói thẳng tại mục của nó: **gate không phải `tools/verify.sh`** mà là `cargo run -p xtask -- verify` (§4), **`xtask/src/laws.rs` đánh số #1–#14 của riêng repo** trong khi luật dùng chung là L02–L21 + L24-lite + L25 của bản vibe — hai hệ số sống độc lập, cấm trích lẫn, và **trạng thái skip riêng** `SKIP (<Tnnn> chưa DONE)` / `SKIP (pre-init)` với verdict `GATE: SKIP (pre-init)` exit `2` (§4; `PASS`/`FAIL`/`SKIP` là ba trạng thái của vibe §3). Những chỗ đó chép vào `AGENTS.md` cùng shape block. Không có khai báo nào về "đang ở đâu": `SKIP (<Tnnn> chưa DONE)` suy thẳng từ ô `Status` của row mà bước gate mang ID (§4). Quy ước riêng của repo, lớn hơn sàn vibe: **một hàng = một branch = một PR** (vibe cho phép gộp việc nhỏ vào một PR nhiều commit; ở đây mỗi row đủ lớn để tách riêng). Row đóng thế nào (vibe §6): PR còn mở thì row để `DOING` + `PR #N` ở `Notes/PR` của registry; merge xong **owner** lật `DONE` trên `main` (trực tiếp hoặc cuộn vào PR kế tiếp) — agent không bao giờ commit thẳng `main` (L10; ngoại lệ duy nhất là seed commit một lần của Bootstrap §4) và **không gate nào ép** việc lật.


## §4 Gate và laws

Gate viết bằng Rust (`xtask`); law engine và runtime không cần Node. Step frontend gọi npm — Node là prereq của **step đó**, không phải của gate, và step đó in `SKIP (T006 chưa DONE)` cho tới row clone UI. `ts-types` cùng điều kiện: chưa có `desktop/` thì chưa có gì để sinh.

```sh
cargo run -p xtask -- verify                            # THE verdict
cargo run -p xtask -- laws                              # laws alone
cargo run -p xtask -- laws --write                      # sau một catalog change cố ý
cargo run -p xtask -- build-sidecar --stage --release   # stdout CHỈ là absolute executable path
cargo run -p xtask -- wire-corpus <backend>
cargo run -p xtask -- platform-counts <crate>
cargo run -p xtask -- ts-types                          # sinh TS types từ protocol — có từ T006
cargo run -p xtask -- ts-types --check                  # đỏ khi file đã commit lệch protocol
cargo test -p <crate>                                   # KHÔNG dùng cargo run trên library crate
```

| Điều kiện | Literal trên stdout | Exit |
|---|---|---|
| Không có `FAIL` (còn lại `PASS` hoặc `SKIP (reason)`) | `GATE: PASS (<a> pass, <s> skip)` | `0` |
| Có ≥1 `FAIL` | `GATE: FAIL (<N> check(s) failed, <a> pass, <s> skip)` | `1` |
| Repo chưa có commit nào | check cần SHA in `SKIP (pre-init)`; không có gì chạy thật → `GATE: SKIP (pre-init)`: chưa có gì trên đĩa thì gate không được cấp mã xanh (L02) | `2` |

Mỗi check chỉ có **ba trạng thái**: `PASS`, `FAIL`, `SKIP (<reason>)` (vibe §3). `<a>` = số check pass thật, `<s>` = số check skip; `SKIP` **không** cộng vào `<N>`. **`FAIL` thắng**: run vừa có FAIL vừa có SKIP → `GATE: FAIL` exit 1, các check kia vẫn in trạng thái. Dòng tổng bắt buộc mang `<a> pass, <s> skip`; riêng `GATE: SKIP (pre-init)` chỉ in khi chưa có gì chấm được — run chưa có commit thì mọi check cần sha chưa đo gì, in xanh là gate tự lừa (L02). Không có tầng trạng thái trung gian nào (INCOMPLETE / UNVERIFIED / UNPROVEN / PENDING / DELEGATED / CLOSE-PENDING đều bị bỏ theo vibe §3) — thứ gì không PASS thì là FAIL kèm lý do, hoặc SKIP nêu rõ lý do trong danh sách đóng.

| Trạng thái | Khi nào |
|---|---|
| `FAIL` | precondition thiếu hoặc hỏng — **một precondition hỏng là một failure**; artifact của row đã `DONE` mà thiếu |
| `PASS` | check chạy thật và đúng; security check/hard gate chỉ được PASS sau khi đã chứng minh đỏ được trên fixture cấy lỗi (L04, dưới) |
| `SKIP (<Tnnn> chưa DONE)` | bước gate thuộc một row registry chưa `DONE` — đọc ô `Status` của row đó trong `docs/TASKS.md` |
| `SKIP (<reason>)` | **chỉ** runner fact có dòng ở danh sách đóng dưới: `SKIP (pre-init)` · `SKIP (chưa đo)` |

`SKIP (<Tnnn> chưa DONE)` là **khai báo đọc từ registry**, không suy từ filesystem: mỗi bước gate mang đúng ID row sở hữu nó và đọc ô `Status` của row đó trong `docs/TASKS.md`. `xtask` đọc registry chứ không suy từ việc file có tồn tại — nếu không thì xoá nhầm một file egress giữa dãy làm law egress thành `SKIP (Tnnn chưa DONE)` thay vì FAIL. Artifact của row đã `DONE` mà thiếu → **FAIL**; row đã `DONE` mà bước của nó vẫn in `SKIP (<Tnnn> chưa DONE)` → **FAIL** — gate đang nói dối về chính mình. Bước không có row chủ trong registry là lỗi gate → `GATE: FAIL` exit `1`.

**`SKIP` hợp lệ — danh sách đóng; ngoài ba cái tên dưới đây, thiếu artifact/tool là `FAIL` nêu cái absent:**

| `SKIP` reason | Khi nào |
|---|---|
| `SKIP (<Tnnn> chưa DONE)` | ở trên — đọc từ ô `Status`, không phải runner fact |
| `SKIP (pre-init)` | repo chưa có commit nào — mọi check cần SHA chưa đo gì, verdict `GATE: SKIP (pre-init)` exit `2` |
| `SKIP (chưa đo)` | số tham chiếu chưa đo (L25): trần 520 bytes của law #11, mốc 85% auto-compact, trần 130 s của `fuzz`, rust-version §1 — gate in số đo, không chấm ngưỡng chưa có; đo xong thì check thành `PASS`/`FAIL` |

**Security check và hard gate phải chứng minh đỏ được (L04; vibe §3 bỏ failing-first test bắt buộc cho prose/markdown):** luật chưa đỏ trên fixture thật thì chưa phải luật (§4 laws) — mọi law trong `laws.rs` và check secret/machine-path của `xtask` phải có ca cấy lỗi cho `FAIL` trước khi được tính `PASS`; thiếu bước đó, check là `FAIL` kèm lý do, không in `PASS`.

**Test tự khai:** mỗi step đếm số khai báo `#[test]` trong sources và đòi **đúng số đó** pass, zero ignored/skipped; một test bị xoá không thể làm run ngắn thành xanh. Lưu ý hai con số khác nhau: số `#[test]` suy ra từ sources là **kỳ vọng tự tính mỗi lần chạy** (xoá test thì kỳ vọng giảm theo — cái nó bắt được là test bị skip/ignored hoặc bị đánh bại im lặng), còn `tools/platform_test_counts.txt` là **pin tuyệt đối theo distro** cho `platform.yml` (§4 CI) và chỉ có giá trị sau khi T039 đo thật. Đừng lẫn hai cái thành một luật. Kết quả frontend lấy từ Vitest JSON reporter. Mỗi run in log directory của nó; step fail in full log; gate chạy nốt phần còn lại.

**CI:** `ci.yml` có **một job**: `verify` chạy đúng lệnh gate local (`cargo run -p xtask -- verify`) và là required check duy nhất — không có job landing nào riêng (vibe §3; row `DONE` do owner lật trên `main`, §6). `build-sidecar --stage --release` chạy **trước** `verify` (gate từ chối restage artifact nó audit) là hình thái của `ci.yml` **từ T034**, lúc lệnh đó và artifact cùng tồn tại; `ci.yml` do T003 dựng không được gọi lệnh chưa hạ cánh. Cũng từ T003, gate có bước scan secret trên file tracked — nằm **trong** `xtask verify` chứ không phải script riêng chỉ CI chạy, vì CI và local phải dùng đúng một lệnh (L03); L17 nói thiếu scanner là FAIL, T017 mở đủ bốn dạng. Runner Linux, không job khác OS. **`ci.yml` không được đặt `on.pull_request.paths:` ở top-level** — nó chứa required check `verify`, lọc path nghĩa là một PR chỉ sửa `docs/**` không bao giờ có báo cáo và kẹt deadlock chờ status không tồn tại; `paths:` chỉ dành cho job/workflow optional, tức đúng chỗ `platform.yml` đang dùng (reporting-only, không chặn merge). `platform.yml` là ma trận **hai distro Linux**, gọi `platform-counts` thay vì `cargo test` (một distro compile không kịp test nào in `0` và xanh), reporting-only trước, strict sau khi có số đo; số pin trong `tools/platform_test_counts.txt` và drift làm đỏ job; trigger lọc theo path — một PR tài liệu không đáng chiếm một lượt ma trận hai distro; phút Linux trên repo public không phải thứ phải dành dụm, nhưng một host chưa đo thì vẫn chưa được đóng đinh số.

### Machine laws trong `xtask/src/laws.rs`

`AGENTS.md` là authority. Dựng law **cùng commit** với behaviour mà nó giữ; luật chưa đỏ trên fixture thật thì chưa phải luật. Thứ tự đánh số là numbering của repo này, ghi rõ trong `AGENTS.md`.

| Law | Nội dung | Cưỡng chế từ |
|---|---|---|
| #1 | Platform adapters Linux: quét **đúng danh sách cây đóng ở §2** đã tồn tại trên đĩa (không glob `*/src` — xem Bất biến), `OS_ALLOWED`, và **không `#[cfg]` ngoài Linux**. Nửa `#[cfg]` dựng ở **T010** — row đầu tiên viết code OS-specific trong `supervisor/src/platform/` — nửa `OS_ALLOWED` hai chiều dựng ở T022; cả hai dựng cùng commit với behaviour mà chúng giữ (§4) | T010 |
| #2 | non-async `#[tauri::command]` không gọi `blocking_*` → deadlock picker; `async fn` thì được | commit đầu có command đó (T032) |
| #3 | Prompt pin: hash `TOOLS_JSON` + head `CHAT_RULES` vào `tools/prompt_pin.txt` — prefix phải byte-identical để mọi provider reuse cache | T020 |
| #4 | Python-free: bất kỳ `.py` nào fail gate. Ngoại lệ duy nhất có thể xin: server Python trong `mcp/<server>/` — **chưa chốt / chờ owner** | T002 |
| #5 | Registry khuôn bảng — một phép kiểm duy nhất, đọc `docs/TASKS.md` trên **working tree đang checkout**: đúng bốn cột `ID`, `Task`, `Status`, `Notes/PR`, không lệch cột, `Status` trong `{TODO, DOING, DONE, DROPPED}`, row `DONE` mang `PR #N` (hoặc `@ <sha>` khi việc không có PR) ở `Notes/PR`. Đọc working tree vì bảng bị gõ nát phải đỏ ngay trong PR chứ không đợi merge xong mới đỏ trên `main`. Vibe §6: row `DONE` do **owner** lật trên `main` sau merge — gate không ép, không có job nào đọc forge API (vibe §3); law #5 không phải claim về `main`. pre-init → `SKIP (pre-init)` | T002 |
| #6 | One instance: `tauri_plugin_single_instance::init` phải được register | T032 |
| #7 | Wire corpus: mỗi backend drive được cần `fixtures/<backend>/MANIFEST.json` + ledger `kept`/`bytes`/`sha256`; một JSON value mỗi dòng; không home path/credential/token trong bytes; không sửa frame đã commit | T014 |
| #8 | Panic ratchet: `.unwrap()` ngoài `#[cfg(test)]` cần row count đúng trong `PANIC_DEBT`; xoá unwrap thì hạ row cùng commit. Dựng ở **T002** vì `xtask/src` đã thuộc danh sách quét: `PANIC_DEBT` mở với đúng số unwrap có mặt lúc đó, từ đó chỉ được **giảm** | T002 |
| #9 | Tool surface: name-list khớp nhau, tách LLM-facing ⊥ host-internal; thêm row không có arm → đỏ | T018 |
| #10 | Manifest floors: `rust-version` khớp `Cargo.lock` **duy nhất ở root**; đồ án là closure của `cargo metadata --locked`, chấm trên **danh sách đóng `MSRV_CRATES`** hai chiều với `members` (crate chưa chấm → đỏ, tên lạc khỏi workspace → đỏ); floor thấp hơn closure, thấp hơn path dependency nó trỏ tới, hoặc crate thành viên không khai floor → đỏ | T008 |
| #11 | Catalog budget: mỗi entry `TOOLS_JSON` ≤ 520 serialized bytes (số tham chiếu — **chưa đo** trên catalog repo này); headroom thật **chưa đo**; catalog không nạp vào context CLI ngoài | T020 |
| #12 | Palette pin: mọi `--color-` hash vào `tools/theme_pin.txt` (structural token test không thấy re-tint) | commit đầu có token đó (T006) |
| #13 | Handoff là wire type (`HandoffCard` / `TeamPlanDag`), không phải prompt text. Luật đọc **chính type** chứ không đọc lại luật của nó: frame trong `HANDOFF_TREE` phải decode qua `HandoffObject::decode` rồi pass `validate()`/`covers()`, và payload của card không được xuất hiện trong text của `PROMPT_SURFACES` | T007 |
| #14 | Dependency licence allowlist | T002 |

**Law #14:** khai báo ở T001, cưỡng chế từ T002 (`xtask` đã có dep thật). Exact match SPDX; parser hiểu biểu thức `OR`/`AND`/ngoặc — `GPL`/`LGPL`/`AGPL`/`MPL` chỉ FAIL khi không còn nhánh `OR` hợp lệ. Allowlist chín id: `MIT`, `Apache-2.0`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `Unicode-3.0`, `Zlib`, `CC0-1.0`, `Unlicense`; ngoài chín id → FAIL chứ không cảnh báo; licence permissive mới hợp lệ thì owner duyệt rồi bổ sung exact id trong cùng PR. `BSD` trần không phải SPDX id. `--locked` chỉ cấm sửa lockfile, cờ chặn mạng là `--offline`/`--frozen`. Phần npm deps của `desktop/` chưa có gate nằm ở §8, nơi khai ba **mục mở** chờ owner.

**Licence repo: All Rights Reserved**, không MIT. `LICENSE` + `README §Licence` là hai chỗ duy nhất. Law #14 chỉ quét **dependency** — gate xanh không chứng minh đã đổi licence của repo.

**Tên dữ liệu được luật/row dùng như thể đã tồn tại — danh sách đóng, mỗi tên phải có chỗ định nghĩa và row hạ nó.** Một cái tên xuất hiện trong law mà không có nhà là law không viết được. Bảng này là chỗ **duy nhất** một tên gặp một row — không lặp lại cặp đó trong doc comment:

| Tên | Sống ở đâu | Row hạ lần đầu |
|---|---|---|
| `OS_ALLOWED` | bảng data trong `xtask/src/laws.rs` | T022 |
| `PANIC_DEBT` | bảng trong `laws.rs` — một row = một unwrap được tha | T002 |
| `PANIC_TREES` | danh sách cây trong `xtask/src/laws.rs` — hằng số hạ **cùng luật panic ở T002**, bản đầu **rỗng**; cây `fuzz/` được *thêm vào* danh sách ở **T037** khi fuzz tồn tại (§2 khai `fuzz/` chỉ có path dep nội bộ). `docs/` đứng ngoài luật này theo luật panic chứ không nhờ danh sách — nó chứa markdown, không có code path | T002 · T037 |
| `MSRV_CRATES` | danh sách đóng trong `xtask/src/laws.rs` — crate được law #10 chấm. Từ **T011** gồm năm thành viên có mặt trên đĩa (`process-tree`, `protocol`, `runtime`, `supervisor`, `xtask`); crate vào `[workspace] members` thì vào danh sách **cùng PR** hạ nó, luật đỏ ở cả hai chiều lệch. `fuzz/` đứng ngoài cho tới khi §8 chốt | T008 · T037 |
| `SCAN_TREES` | danh sách đóng trong `xtask/src/laws.rs` — chín cây Rust law #1 được phép đọc, định nghĩa ở §2. `xtask/src/platform.rs` giữ nửa chiều ngược: `OUTSIDE_RUST_LANE` là bốn prefix loại tường minh, và một cây `<crate>/src` có `.rs` trên đĩa mà không có trong `SCAN_TREES` là finding. Danh sách phải sửa **cùng commit** hạ một crate Rust mới | T010 |
| `DRIVERS` | danh sách đóng trong `runtime/src/backend.rs` — tên backend ACP mà build này biết, mỗi cái kèm argv spawn. Row đầu hạ đúng `opencode`; năm CLI còn lại vào **cùng PR với capture của nó** ở T026. Đưa một tên vào danh sách trước khi có capture là biến bảng §5 thành dự đoán | T011 · T026 |
| `runtime::acp::PROTOCOL_VERSION` | revision ACP build này nói. Lệch revision là **từ chối trước khi gửi prompt**, không phải fallback — xem xâu `ready` / `refused` ở `docs/status.md` §4 | T011 |
| `runtime::serve::CHILD_ENV` | mười hai tên env một driver được kế — danh sách nằm ở `docs/status.md` §3, không nằm trong comment | T011 |
| `runtime::serve::STOP_GRACE` | patience mỗi bậc thang khi dừng một driver. Số đo neo nó (stdin đóng → exit) ở `docs/status.md` §2 và `docs/external-backends.md` | T011 |
| `runtime::turn::KNOWN_STOP_REASONS` | tập `stopReason` build này hiểu; reason ngoài tập vẫn map về `failed` **và** tự gọi tên nó là chưa từng thấy trong frame warn | T011 |
| `EGRESS_TOOLS` | hằng số trong `tool-runtime`, danh sách **tool mà chính sidecar dial ra ngoài**, không phải một con số: ba tên ở T025 (`fetch` · `web_search` · `youtube_latest`) và T035 thêm `browse` vào **cùng commit** hạ tool đó — `browse` có mặt ở đây vì sidecar tự fetch rồi mới serve loopback, port loopback là bước nhảy thứ hai chứ không phải nguồn egress. Danh sách **không** gồm tiến trình con do `run_command` sinh: lệnh của user thoát theo luật sandbox/lệnh riêng, không đi qua catalog này | T025 · T035 |
| `TOOLS_JSON` | catalog trong `tool-runtime` | T018 |
| `list_cloud_models` | hàm adapter trong `provider-plane` — tên wire-call thật phải lấy từ capture, đừng đoán endpoint | T021 |
| `protocol::Timing` | type trong `protocol/src/record.rs` — chỗ dùng thật là `Event::TurnFinished` và `SessionRecord.timing`, cả hai cùng một khuôn đo | T009 |
| `protocol::SessionRecord` | type trong `protocol/src/record.rs`, validate bằng luật của `handoff.rs`; schema store tương ứng nằm ở `docs/status.md` §1, DB thật hạ ở row store | T009 · T014 |
| `HandoffCard` · `TeamPlanDag` · `HandoffObject` | type trong `protocol/src/handoff.rs`; `HandoffObject::decode` là ng vào wire, law #13 gọi lại đúng ba hàm `validate`/`covers` chứ không tự viết luật thứ hai | T005 · T007 |
| `HANDOFF_TREE` · `PROMPT_SURFACES` | hai danh sách đóng trong `xtask/src/handoff.rs`: cây fixture luật đọc (`fixtures/protocol`) và bề mặt text nạp cho model (`skills`, `mcp`). Hai cây sau **chưa tồn tại trên đĩa** nên nửa prompt-text chỉ đỏ được nhờ ca cấy; nó cắn thật từ row hạ `skills/` (T028) và `mcp/` (T036) | T007 |
| `ApprovalMode` | enum trong `protocol/src/lib.rs` (§5 đã nêu) | T005 |
| `fuzz-seams` | **bin target của crate `fuzz`** — `fuzz/Cargo.toml` phải khai `[[bin]]` này thì câu "build `fuzz-seams`" ở trên mới chạy được | T037 |
| `CHAT_RULES` | head prompt được hash ở law #3 | T020 |
| `FELINUM_SKILLS_DIR` · `FELINUM_MCP_MANIFEST` · `FELINUM_AGENT_BIN` | env contract (§2, §5) | T028 · T036 · T011 |

**Số tham chiếu chưa đo thì luật in `SKIP (chưa đo)`, không in PASS** (L25). Áp cho trần 520 bytes của law #11, mốc 85% auto-compact, trần 130 s của `fuzz`, và mọi `rust-version` ở §1. Row chốt một mốc mà vẫn còn `SKIP (chưa đo)` thì **dấu hiệu xong của row đó là đã đo ra số**, không phải đã bật được law. Số chưa đo và cờ của nó nằm ở `docs/status.md`, không nằm trong comment của code.

**fuzz/** đứng ngoài theo hướng ngược lại: gate check hygiene harness (`fmt`, `clippy`, build `fuzz-seams`, test riêng — không bao giờ một sweep), vì một finding đỏ là harness đang làm việc.

```sh
cargo build --release -p fuzz
timeout 130 cargo run --release -p fuzz -- --seeds-only
```

`timeout` chỉ bọc lúc chạy, không bọc compile (bọc cả build thì chết giữa compile và báo đỏ như hang). Trần 130 s là số tham chiếu — **chưa đo** trên máy chạy thật. Cờ khác: `--list`, `--target NAME`, `--budget SECONDS`, `--replay FILE...`. Input lỗi rơi vào `fuzz/crashes/` (ignored). `fuzz/` đứng ngoài cả `MSRV_CRATES` lẫn `PANIC_TREES` — **mục mở** ở §8, chờ owner yes, không phải exemption im lặng. `fuzz` fuzz parser của `tool-runtime` và wire của `protocol`/`provider-plane` nên bắt buộc là path dep vào chúng — "std-only" theo nghĩa đen vô lý tại T037 vì không có gì để fuzz. Đổi lại `fuzz/Cargo.toml` **không được có dependency crates.io nào** không có sẵn trong crate bị fuzz; thêm một cái là `named yes` của owner theo L18, không phải chuyện nội bộ của harness.

**Bootstrap — agent tự chạy một lần khi repo chưa bootstrap; prompt seed (§8) ghi named yes tường minh của owner cho đúng khối này** (`git init` · tạo repo **public** trên GitHub · seed commit `--allow-empty` + push `main` · thử bật branch protection). Chạy đúng thứ tự:

1. Việc duy nhất của owner: tạo folder, chép file này vào `docs/SPEC.md`. Từ bước 2 trở đi là agent.
2. `git init -b main`.
3. System packages host (`webkit2gtk-4.1`, `libsoup3`, `gtk3`, `pkgconf` theo §1) — agent **chỉ kiểm tra đã có chưa**; thiếu → **dừng, in đúng lệnh cài cho owner tự chạy** (Arch: `sudo pacman -S --needed webkit2gtk-4.1 libsoup3 gtk3 pkgconf`; Debian/Ubuntu: `sudo apt install libwebkit2gtk-4.1-dev libjavascriptcoregtk-4.1-dev libsoup-3.0-dev libgtk-3-dev libglib2.0-dev`) rồi chờ owner — `sudo` thuộc danh sách cấm của agent, quyền bootstrap không kéo dài sang task sau.
4. `cargo generate-lockfile` ở root — `Cargo.lock` duy nhất (§2) — **không** chạy ở bước này: root `Cargo.toml` (`[workspace]` `members = ["xtask"]` — **không** liệt kê crate chưa tồn tại như `protocol`/`runtime`… kẻo lệnh chết ngay; mỗi row hạ crate mới thì thêm vào `members` cùng PR đó) và `xtask/Cargo.toml` khung là file của scaffold (T001, đoạn Scaffold dưới), manifest chưa có thì lệnh chết; scaffold viết xong hai manifest đó thì chạy `cargo generate-lockfile` một lần (yes nằm trong prompt seed §8) — lockfile ban đầu chỉ khoá `xtask`, deps §1 vào dần theo từng crate khi crate đó được hạ — rồi commit `Cargo.lock` cùng PR T001; law #10 và #14 cần nó mới đo được.
5. `git commit --allow-empty -m "chore(repo): seed"` → tạo repo **public** trên GitHub (`gh repo create --public --source . --remote origin`) → `git push -u origin main` → thử bật branch protection cho `main` qua `gh api`: require a PR + require status check `verify` — free plan làm được vì repo public, và đó là bức tường forge-side cho L10; `gh api` lỗi hoặc check `verify` chưa từng chạy → **dừng mọi push**, in checklist cho owner tự tick: Settings → Branches → rule cho `main`: require a PR + require status check `verify`; protection bật xong mới đi tiếp (L10). Seed commit là commit đầu tiên của repo — push thẳng `main` đúng một lần này là ngoại lệ bootstrap của L10 (prompt seed §8 là named yes tường minh; ngoại lệ này đã ghi trong `HOUSE_RULES_VIBE.md` v1.12, L10). Vibe không có job landing nào — row `DONE` do owner lật trên `main` sau merge (§3, §6). Chưa tạo được remote (thiếu auth `gh`/git, không có mạng) → dừng, báo owner; T003 chưa đóng được (`ci.yml` chưa từng chạy): row giữ `TODO`.
6. `desktop/` **chưa tồn tại ở đây**: Node chỉ vào cuộc ở row clone UI **T006**, và lockfile của `desktop/` do owner sinh ngay đầu row đó bằng cùng một cơ chế, không phải một row riêng.

**Scaffold sau bootstrap (chưa có row nào mở):** agent viết `AGENTS.md` (shape block bảy dòng vibe + 14 laws kèm cột `effective from` ghi ID row + dependency yes log + gaps + **pin version của `docs/HOUSE_RULES.md`**), `docs/HOUSE_RULES.md` (**chép nguyên văn** `notes/HOUSE_RULES_VIBE.md` v1.12, luật L02–L21 + L24-lite + L25 — bản owner đang giữ lúc chép; không tự soạn luật placeholder, không sửa ở phía repo), `README.md` (four promises + quickstart + licence + text About), `CONTRIBUTING.md`, `LICENSE` (ARR), `SECURITY.md`, `.editorconfig`, `docs/TASKS.md` (registry `ID | Task | Status | Notes/PR` — chỉ bảng row, không có trường "đang ở đâu"; row hiện tại là hàng đầu tiên chưa `DONE`), `Cargo.toml` root (`[workspace]` `members = ["xtask"]` — crate mới thêm vào `members` cùng PR hạ nó) + `xtask/Cargo.toml` + `xtask` với lệnh `verify` chưa có law nào (khung thôi — luật và verdict thật là việc của T002), `.gitignore` — `docs/SPEC.md` đã có từ bước 1, đừng chép lần hai — rồi commit trên nhánh `<type>/t001-…` và mở PR base `main` (một hàng = một branch = một PR; không commit thẳng `main`). `docs/tasks/` hạ cùng task doc thật đầu tiên (vibe chỉ đòi task doc cho việc nhiều bước — không có `_TEMPLATE.md`). `ci.yml` là deliverable của T003, không nằm ở scaffold. Scaffold khai file; ngay khi root `Cargo.toml` (`members = ["xtask"]`) + `xtask/Cargo.toml` khung có mặt thì chạy `cargo generate-lockfile` ở root một lần (yes ở prompt seed §8) → `Cargo.lock` ban đầu chỉ khoá `xtask` → commit cùng PR — không `cargo build` thật ở scaffold. `SECURITY.md` và `.editorconfig` đứng ở scaffold chứ không phải mục mở: repo **public** ngay từ commit đầu nên licence + contact bảo mật + editor config là điều kiện của ngày đầu, không của ngày deploy.

**Dấu hiệu bootstrap xong:** `git rev-parse HEAD` ra sha · `origin/main` resolve được. `Cargo.lock` không phải dấu hiệu bootstrap — nó sinh ở T001 (§4 bước 4). Thiếu sha hoặc `origin/main` → repo chưa bootstrap: agent chạy khối trên một lần trước khi làm gì khác. Bước nào không chạy được (thiếu auth `gh`/git, không có mạng, thiếu quyền, thiếu package host) → **dừng, báo owner đúng bước + output thật**, không tự đổi cách khác.

**Ngôn ngữ:** docs, commit, PR, identifier, gate output tiếng Anh. Mọi thứ user nhìn thấy tiếng Việt. Báo cáo owner tiếng Việt. Wire name không dịch (tên tool, event, key JSON, env var, SPDX id). Ngoại lệ cùng loại: **token trạng thái gate là hợp đồng, không phải văn bản để dịch** — `GATE: PASS (<a> pass, <s> skip)`, `GATE: FAIL (<N> check(s) failed, <a> pass, <s> skip)`, `GATE: SKIP (pre-init)`, `SKIP (<Tnnn> chưa DONE)`, `SKIP (chưa đo)`, `SKIP (<reason>)` in ra đúng khuôn chữ, kể cả cụm tiếng Việt trong ngoặc, vì red probe và job CI grep đúng chuỗi đó (L03). Nhãn UI trong file này là mockup English, chưa chốt string.

**Ngân sách comment (L21).** `TNNN`, số `§` hay số dòng của SPEC, chữ law và trạng thái `chưa đo` sống ở `docs/TASKS.md`, task doc, `docs/status.md` — **không** chép vào doc comment hay banner `//!`. Bảng tên↔row ở §4 là chỗ duy nhất hai cái đó gặp nhau.

## §5 Hợp đồng lõi

### Handoff và approval

**HandoffCard + TeamPlanDag** sống trong `protocol`, parse được, mỗi bàn giao để lại đúng một object đã serialize trên wire. Card nêu target CLI, phạm vi file/context, single-writer lease, env allowlist, trần chi phí. External lane phải tự mang cờ `jail: non-enforced` / `egress: provider-managed`. Write ghi mà không cầm lease hiệu lực → **đỏ**, không phải cảnh báo. Plan đã duyệt theo revision hash bao trùm đúng phạm vi trên card; vượt scope thì hỏi lại. Cái cưỡng chế là **single-writer lease gate** trong `runtime/src/team/`, không phải badge trong UI.

**Hai trục approval tách biệt.** `ApprovalMode` (native lane, `protocol/src/lib.rs`): `Ask` không tự trả gì · `Auto` tự trả read/write/run/patch/confirm · `Full` thêm memory. `always_write` phủ cả write family, không per-tool. Không level nào auto-answer card chạm người hoặc public host. `/new`, `/resume`, `/clear`, đổi workspace clear flag `always`. Kinds không bao giờ auto-approve: `fetch`, `search`, `youtube`, `mcp`, và **`browse`** — có hiệu lực từ **T035**, tức row hạ tool cũng là row thêm kind vào danh sách, không trễ hơn commit đó — `browse` mở socket ra host ngoài nên `Full` không được phép biến nó thành đường im lặng; đó là một test, không phải tuning knob. `read` **không** nằm trong danh sách đó: nó không mở socket, đã bị jail của T019 chặn ra ngoài workspace, và T030 cần read-only worker chạy song song — giữ `read` ở danh sách cấm là biến `Auto` thành một chế độ phải gõ từng câu. Handoff approval là trục riêng, đơn vị được duyệt là work-unit trong DAG.

**Bằng chứng từ capture đầu tiên, ghi lại vì nó đổi giả định của row sau:** `OpenCode 2.5.1` chạy một lệnh shell thật trong một turn thật **mà không gửi `session/request_permission` nào** (`docs/external-backends.md`, finding 1). Đường gate mà T012 dựng vì thế không được thiết kế quanh việc CLI tự hỏi — câu hỏi duyệt phải do felinum dựng từ card, còn khung `session/request_permission` vẫn được implement vì protocol định nghĩa nó và vì các CLI khác có thể dùng.

### Backend ngoài — chín cái, sáu ACP + ba preset

Bảng này là điểm xuất phát, không phải bằng chứng: mỗi ô phải được một capture xác nhận (`docs/external-backends.md`).

| Backend | Wire | Spawn | Sign-in | Capture phải trả lời |
|---|---|---|---|---|
| OpenCode | ACP | `opencode acp` | `opencode auth login`, xem `auth list` | binary có thể không trên PATH (bản bundle trong app) → scan riêng. **Đã trả lời 2027-01-02**: không có executable nào trong `PATH`, tên chỉ là shell function → `--program` là đường chính thức; toàn bộ capture ở `docs/external-backends.md` |
| Antigravity | ACP | `agy acp` | `agy acp --login` (không có subcommand `login`), `agy usage` | binary không tự vào PATH; test bằng shell tương tác; IDE ≠ CLI |
| Qoder | ACP | `qoder --acp` | `qoder login` hoặc env `QODER_PERSONAL_ACCESS_TOKEN` | env token là opt-in tường minh, đi qua allowlist |
| Kilo | ACP | `kilo acp` | `kilo auth login` / `kilo auth list` | credential là oauth của gateway riêng → model id từ list của nó |
| Cline | ACP | `cline --acp` | `cline auth [provider]` hoặc `-k <key> -m <model> -b <url>` | không có subcommand status → wording "chưa chắc đã sign-in" |
| Copilot | ACP | `copilot --acp` | `copilot login` · `--device-code` · `--with-token` **qua stdin** | không bao giờ truyền token qua argv (lộ trong `/proc/<pid>/cmdline`) hay in ra log |
| Crush | HTTP/SSE `/v1`, one workspace one session | `crush server` | `crush login [platform]` / `crush auth` | grant qua `POST /v1/permissions/grant` = `allow`/`deny`; config path phải capture, đừng đoán |
| Codex | JSON-RPC stdio | `codex app-server --stdio` | `codex login` (hoặc `--with-api-key` qua stdin), `codex login status` | `thread/start` một lần, `turn/start` mỗi prompt; approval `accept`/`acceptForSession`/`decline`; subscription ≠ API key |
| ccode | NDJSON persistent child, `--include-partial-messages` | binary + cờ spawn: **chưa chốt / chờ owner** | không có subcommand `login` | `can_use_tool` trả `allow` (echo input)/`deny`; key không borrow được từ settings |

Credential CLI tự lưu ở store riêng của từng CLI; code khám phá qua `PATH` + lệnh của chính CLI, **không hard-code** đường dẫn. Nút **Check sign-in** hỏi chính CLI: wording cố định, không raw output, advisory, **không disable gì**. Upstream hỏng ≠ app hỏng. MCP: `mcp/mcp.json` sửa tay và không gì launch từ đó nếu thiếu consent khớp **fingerprint tính lại trước mỗi launch**; server chạy trong PID + user namespace riêng; `CLONE_NEWUSER|CLONE_NEWPID` có thể bị tắt trên một số distro → **không xin được namespace thì từ chối launch**, không chạy server thiếu cách ly; thiếu key `agents` trong manifest → session bắt đầu với zero server. Schema `mcp/mcp.json`: **chưa chốt / chờ owner**.

### Egress invariant (native lane)

`Target` mang `SocketAddr` pinned optional; `dial` obey nó hoặc resolve như trước. Bất biến: **một** lookup, **mọi** answer được kiểm, socket dial **chính address đã kiểm**; chỗ nào resolve hai lần là DNS-rebinding/TOCTOU. Grammar là `inet_aton` đầy đủ, không phải `Ipv4Addr::from_str`. Card in address đã resolve. Loopback **không** miễn resolve-once: owner pin tường minh thì dial thẳng, `localhost` nhập free-text vẫn phải resolve và vẫn in address. TLS SNI và header `Host` vẫn mang hostname gốc. Lookup lẫn public/private: chặn cả tên, hoặc chỉ dial answer đã qua policy — chọn một, ghi vào `docs/status.md`. Bảng test T015 phải có case cho `2130706433`, `0x0a000001`, `0177.0.0.1`, `::1` và dạng nén, `::ffff:127.0.0.1`, `0.0.0.0`, `100.64.0.0/10`, `169.254.169.254`, cả dải `127.0.0.0/8`, trailing dot, userinfo, và redirect hop.

### Provider menu

Bảng dưới có **mười ba row**: **mười một provider** (bốn cloud: Google, Groq, OpenRouter, Z.ai; Cloudflare Workers AI; **năm free gateway** — `dl.new`, Coarena, 100millionseek, NaraRouter, Quotum; **một local AI gateway** — OmniRoute) cộng **hai ô mở** (custom endpoint, local server). Mỗi row là một secret slot riêng qua Secret Service → thêm row = thêm adapter + fixture capture (law #7) + một trang `docs/external-backends.md`. Model giá 0 badge `free` và sort đầu; provider không publish pricing → `no data`, không đoán.

| Provider | Lấy model id | Hành vi phải có test **cùng commit** với adapter (mọi ô chưa capture thì **chưa đo**) |
|---|---|---|
| custom OpenAI-compatible | `list_cloud_models`; endpoint im lặng → field ở lại free-text | route có đổi model / giữ prompt không — dấu hỏi mở |
| Google | `list_cloud_models` | pricing + 429 shape — kiểm trước khi viết UI `no data` |
| Groq | `list_cloud_models` | pricing + 429 shape |
| OpenRouter | `list_cloud_models` | aggregator → nghiệm thu bằng checklist của `dl.new` |
| Z.ai | `list_cloud_models` | pricing + 429 shape |
| Cloudflare Workers AI | không publish list → gõ `@cf/<publisher>/<model>` | row duy nhất mang placeholder `.../accounts/{account_id}/ai/v1`, sửa trước khi save key |
| dl.new | `list_cloud_models` | **không phải host của model**: tự đổi model, `model` của reply tên upstream, thông báo nằm trong assistant text → UI hiện cả hai id hoặc warning |
| Coarena | `list_cloud_models` | **giữ lại prompt và reply** nó phục vụ → data policy ngay cạnh ô nhập key |
| 100millionseek | `list_cloud_models` | chưa có ghi chú hành vi nào — bắt buộc capture trước khi tin vô hại |
| NaraRouter | `list_cloud_models` | chưa có ghi chú hành vi nào — như trên |
| OmniRoute | `/v1/models` của gateway; không trả lời → free-text | **local AI gateway, OpenAI-compatible, endpoint mặc định `http://localhost:20128/v1`**, có route upstream → checklist của `dl.new` + checklist loopback (§5) |
| Quotum | `list_cloud_models` | free key + queue: `429 free-queue-full` kèm `retry-after` là **đang chờ**, đừng render thành failure |
| local server (`llama-server`, optional) | `/models` | chỉ là một loopback endpoint, vẫn qua egress gate — không phải yêu cầu để chạy repo hay gate |

Bảng không đầy đủ theo construction: nó chỉ chứa tên nào một lần chạy thật để lại dấu vết. Router thiếu trong bảng = secret slot thiếu + adapter thiếu + fixture thiếu, không phát hiện được từ trong repo.

### Tool plane, skills, record

**Tools:** `read_file`, `list_dir`, `workspace_tree`, `search`, `write_file`, `apply_patch`, `run_command`, họ `git_*`, acceptance runner, `fetch`, `browse`, `web_search`, `youtube_latest`, ba tool pure Rust đọc/điền/tạo `.docx`/`.pptx`/`.xlsx` không cần cài gì, và `office_render` drive `soffice` local (**optional, gate không bao giờ install**) — chỉ viết cạnh document sau khi có card riêng. `browse` nhận card như `fetch` rồi serve **đúng một trang** từ loopback port cho web engine của app — bên gọi ra ngoài vẫn là sidecar, nên nó đi qua resolve-once (§5) và vào `EGRESS_TOOLS` trong **cùng PR** hạ tool ở T035: không gì định danh bạn được gửi, không cookie host thật, frame sandbox, chỉ `GET`/`HEAD` tới origin đã duyệt, thả port ngay. **Chưa chứng minh được mọi subrequest đi qua request-handler thì `browse` không bật** — nó phụ thuộc desktop nên đứng cuối dãy, ở **T035**.

**Skills:** folder có `SKILL.md`, ba tier: project → user config → **pack trong `skills/` của repo** (không nhúng vào crate, sidecar đọc qua `FELINUM_SKILLS_DIR`). Danh tính pack: **chưa chốt / chờ owner**. Chỉ dòng listing nằm trong prompt để prefix byte-stable; body đi theo khi model gọi `use_skill`; `/skill <name>` arm cho CLI ngoài.

**Một turn = một run block:** head row nói cả turn tốn bao nhiêu, mỗi write hạ xuống giữ một checkpoint restore được đúng diff đã ghi, trần seconds/tokens/credits arm trần và dừng ở trần. Loop guard dừng turn tự lặp (hai edit byte-identical cùng build error, cùng failure hai lần, cycle `A → B → A`). Auto-compact khi backend báo prompt cuối vượt **85%** window (số tham chiếu từ build khác — **chưa đo** trên catalog thật của repo này). Read-only và review worker chạy song song với giới hạn đếm được; **multi-writer chỉ sau khi `bench/` có số đo** cô lập worktree/diff queue mua được gì.

**Session record là việc sớm, không phải việc sau:** `memory`, `session_search`, `/recall`, sidebar history không tồn tại nếu backend external nhận store rỗng. Store thật nằm ở XDG state (không phải `/tmp`), SQLite + FTS, row T014 trong M1, cho cả native lẫn external; record phải trả lời work-unit nào, lease nào, bao nhiêu token/giây.

**Docs:** `docs/SPEC.md` (file này) · `AGENTS.md` · `docs/HOUSE_RULES.md` · `README.md` · `CONTRIBUTING.md` · `LICENSE` · `docs/TASKS.md` · `docs/tasks/` (task doc cho việc nhiều bước — tuỳ chọn theo vibe, không phải row registry) · `docs/status.md` (contract exhaustive — mọi cap, refusal message, recovery path, wire action; mở T009 → đóng T040, sửa trong cùng PR merge behaviour) · `docs/orchestration.md` (T005) · `docs/external-backends.md` (T011, T026–T027) · `docs/desktop.md` (T033: layout, bảng chord chính thức, chuỗi UI tiếng Việt) · `docs/how-it-runs.md` (T010) · `docs/adr/` theo L20 chuẩn: chỉ cho quyết định kiến trúc **khó đảo ngược**, hạ cùng row đưa ra quyết định đó — đây là luật chung áp dụng bình thường, **không** phải deviation thứ tư của repo và không cần owner yes từng cái.

**Phạm vi đã cắt — mail/Gmail:** không có capability gửi/đọc mail, không phải ẩn UI. Seam nếu sau này muốn: MCP server ngoài, không phải tool built-in. Sáu bất biến vẫn phải sống: blacklist kinds auto-approve · `Target` pinned · egress resolve-once · untrusted-content marking trên write card sau đó · secret scrub cho CLI child · secret scan (raw / compacted / base64 / wrapped).

## §6 Roadmap — T001–T040, chạy thẳng một dãy

Đơn vị tổ chức duy nhất là row, không có tầng nào ở giữa. Bảng dưới đọc từ trên xuống chính là thứ tự làm: hàng đầu tiên chưa `DONE` là việc hiện tại, và phụ thuộc bao giờ cũng trỏ về ID nhỏ hơn — thấy mình cần artifact của row phía sau thì dời row đó lên và đánh lại ID cho liền dãy (quy ước repo — vibe §3 bỏ L23 nên không có ID bất biến: note chưa vào repo thì còn xếp lại được), không nhảy số, không "làm tắt row cuối trước rồi quay lại".

Dãy đã xếp theo phụ thuộc: `protocol` (T004–T005, wire + handoff types) → **clone `desktop/` browser-only từ prototype, mock lấy type sinh từ contract** (T006) → spawn tối giản (T010–T011) → **một external CLI chạy thật và có record** (T012–T014) → egress/secrets native lane (T015–T017) → tool plane (T018–T025) → scale-out + bench (T026–T031) → desktop nối wire thật (T032–T035) → ngoại vi (T036–T040). UI dựng sớm ở **T006** nên mỗi row sau áp thẳng vào màn đã có thay vì chờ tới lúc nối wire mới có thứ để nhìn. `xtask` không còn "chạy song song": khung verify + laws là việc của **T002**, phần gọi npm là việc của **T006**, mỗi thứ đứng đúng chỗ của nó. Mỗi row kết thúc bằng gate xanh; behavior change có test failing-first (L04 — đỏ trước, xanh sau), prose/markdown không đòi probe (vibe §3). ID là đề xuất cho registry trống; một hàng = một branch = một PR (quy ước repo, §3).

| ID | Việc | Lệnh | Dấu hiệu xong |
|---|---|---|---|
| T001 | AGENTS (shape block bảy dòng vibe + 14 laws + `effective from` + yes log + gaps + **pin version HOUSE_RULES**) · HOUSE_RULES (chép nguyên văn) · README + text About · CONTRIBUTING · LICENSE ARR · registry · `Cargo.toml` (`[workspace]` `members = ["xtask"]`; mỗi row hạ crate mới thêm vào `members` cùng PR) + `xtask` khung + `cargo generate-lockfile` một lần (yes ở prompt seed §8) → `Cargo.lock` (ban đầu chỉ khoá `xtask`) — `docs/SPEC.md` đã có từ Bootstrap bước 1, đừng chép lần hai | `diff docs/HOUSE_RULES.md <bản gốc ở notes/HOUSE_RULES_VIBE.md>` rồi đếm dòng law trong `AGENTS.md` | governance đọc được; pin trong entry file khớp header bản chép; licence khớp README; gate **chưa tồn tại ở row này** (`xtask` là T002) nên không có lệnh gate để chạy; `ci.yml` không ở đây |
| T002 | `xtask`: verify/laws + law #4 #5 #8 #14 + định nghĩa literal verdict/exit | `cargo run -p xtask -- verify` | law #5 đỏ trên cell sai khuôn, cell lệch cột, `Status` ngoài tập; bảng nát trên working tree đỏ mà không cần ai merge; unwrap mới ngoài `#[cfg(test)]` → đỏ; `.py` đỏ; PASS in đúng khuôn `GATE: PASS (<a> pass, <s> skip)`; pre-init in `GATE: SKIP (pre-init)` exit 2 |
| T003 | `.github/workflows/ci.yml`: một job `verify` (required check duy nhất, chạy đúng lệnh gate local; không có job landing nào — vibe §3). Scan secret vào `xtask verify`, không phải script riêng | `cargo run -p xtask -- verify` | CI và local chạy **cùng một lệnh**; required check `verify` chạy trên PR; gate đỏ trên fixture chứa token; **chưa** có `build-sidecar` — lệnh đó hạ cánh ở T034, `ci.yml` gọi lệnh chưa tồn tại là lỗi của row này |
| T004 | `protocol`: event types + NDJSON + golden-byte parity + `fixtures/protocol` | `cargo test -p protocol` | đổi một byte golden → đỏ |
| T005 | `HandoffCard` + `TeamPlanDag` + lease/cap types; `docs/orchestration.md` | `cargo test -p protocol` | schema trả lời đủ, không field nào suy từ prompt text: target CLI · phạm vi file/context · single-writer lease · env allowlist · trần chi phí · cờ lane (`jail: non-enforced` / `egress: provider-managed`) · revision hash của plan duyệt. Đúng một object serialize trên wire cho mỗi bàn giao |
| T006 | Clone `desktop/` từ prototype **trước khi có UI thật**. Prototype là **đầu vào owner đặt vào repo ở đầu row này** (§8) — đã đo trên bản đó: 29 biến / 57 dòng khai báo (27 biến màu + `--shadow-lg` + `--drawer-w`). Bản clone port 27 biến màu sang `@theme` thành 30 token, thêm `--color-accent-hit` / `--color-pending-soft` / `--color-danger-soft`, thành **60 dòng `--color-`** (30 × 2 khối theme) và **60 dòng pin**; `--shadow-*` vẫn là token cấu trúc, đứng ngoài pin. Vite + React 19 + TS + Tailwind v4 chạy browser-only; mock adapter lấy type **sinh từ `protocol`** bằng `cargo run -p xtask -- ts-types` (hand-rolled trong `xtask`, không dep crates.io mới — muốn dùng `ts-rs` là named yes, L18); port biến CSS vào `@theme`, và **cùng commit** khai báo `--color-` đầu tiên kèm `tools/theme_pin.txt` (law #12) | `cargo run -p xtask -- ts-types && npm --prefix desktop ci && npm --prefix desktop run build` | `desktop/` render đủ bảng của prototype bằng dữ liệu mock; `ts-types --check` đỏ khi file đã commit lệch `protocol`; đổi một `--color-` ngoài pin → law #12 đỏ ngay từ chính row này; `desktop/src` vẫn không chạm fs/shell/secrets |
| T007 | law #13 — handoff là declared type. `xtask/src/handoff.rs` đọc frame qua **chính** `HandoffObject::decode` + `validate`/`covers` của `protocol` (xtask path-dep vào protocol theo bảng layout §2), cộng fixture `fixtures/protocol/handoff.ndjson` — **4 frame đã commit: 1 plan + 3 card** (2 external `non-enforced`/`provider-managed`, 1 native `enforced`/`sidecar-resolved`) | `cargo run -p xtask -- laws` | card không parse được → đỏ; thiếu cờ non-enforced → đỏ; write không lease → đỏ; ba ca đó cùng ba ca card lạc plan / không có plan / nằm trong text của skill pack là `law-13-handoff-is-wire-data-red-proof`, chạy cả khi luật đang `SKIP (T007 chưa DONE)` |
| T008 | law #10 manifest floors đo từ root lock. `xtask/src/msrv.rs` đọc closure của `cargo metadata --format-version 1 --locked` — **17 package, cả 17 mang `rust_version`**, trần cao nhất phía crates.io là 1.85 (`indexmap` 2.15.0 · `hashbrown` 0.17.2), hai crate thành viên khai 1.88 — và chấm trên `MSRV_CRATES`. **Sàn thật của workspace là 1.85**: edition 2024 đòi `rust-version ≥ 1.85.0`, nên hạ xuống dưới con số đó chết ở cargo chứ không tới luật | `cargo run -p xtask -- laws` | hạ floor của `xtask` xuống 1.86 (path dep `protocol` đòi 1.88) → `FAIL law-10-manifest-floors (xtask declares rust-version 1.86, but protocol 0.1.0 in its graph demands 1.88)`; thêm `protocol/Cargo.lock` → đỏ vì một lockfile duy nhất; thành viên thiếu `rust-version`, thành viên lạc khỏi danh sách, danh sách gọi tên không còn trong workspace, closure rỗng — bốn ca đó cộng ca demand tới qua edge bắc cầu là `law-10-manifest-floors-red-proof` (8 ca), chạy cả khi luật đang `SKIP (T008 chưa DONE)` |
| T009 | Session-record schema khai báo trước backend đầu + mở `docs/status.md` | `cargo test -p protocol` | `protocol::Timing` có chỗ dùng thật; FTS schema có trong doc |
| T010 | `process-tree` + `supervisor`: group kill, instance/workspace locks, env allowlist + strip `FELINUM_*` · **`docs/how-it-runs.md`** · law #1 nửa `#[cfg]` dựng cùng commit | `cargo test -p supervisor` | `printenv` trong child chỉ ra biến allowlist; `Esc` giết cả group; doc describe run loop tồn tại; `#[cfg(target_os = "windows")]` fixture → law #1 đỏ |
| T011 | ACP client drive một backend + sidecar binary + `serve` + REPL tối giản | `cargo test -p runtime` | một work-unit thật chạy qua ACP; `ready` lệch version in ra REPL + `docs/status.md` |
| T012 | Handoff card trên REPL + batch approve cấp plan/DAG | `cargo run -p xtask -- verify` | không bàn giao nào chạy thiếu decision; 40 call ≠ 40 lần gật |
| T013 | Single-writer lease gate + trần per work-unit | `cargo test -p runtime` | hai unit claim một file → cái thứ hai chờ; unit lặp bị trần dừng |
| T014 | Wire capture + session store XDG + SQLite FTS + code law #7 + ledger writer + `wire-corpus` | `cargo run -p xtask -- wire-corpus <backend>` | `/recall` query được từ REPL; ledger khớp `kept`/`bytes`/`sha256`; capture được scanner của T003 quét, phần dạng chưa quét tới thì ghi gap (closes ở T017) **Mốc: M1** |
| T015 | Bảng test egress — mọi họ address §5, chạy ĐỎ trước khi có transport | `cargo test -p provider-plane` | mỗi họ có case; grammar `inet_aton` đủ |
| T016 | `Target` pinned + resolve-once + card in address đã resolve | `cargo test -p provider-plane` | private ở answer nào cũng bị chặn; socket dial address đã kiểm; SNI giữ hostname gốc |
| T017 | Secret scan đầy đủ (raw/compacted/base64/wrapped) + secret slot **per provider** | `cargo run -p xtask -- verify` | corpus không còn home path/token; bốn dạng đều đỏ; fixture cũ lọt scan → đỏ; mỗi provider row = **một** slot, model dùng chung key của provider nó (§5) **Mốc: M2** |
| T018 | `tool-runtime`: catalog LLM-facing ⊥ host-internal (law #9) | `cargo run -p xtask -- laws` | host-internal vắng trong `TOOLS_JSON` nhưng có đúng một arm; row không arm → đỏ |
| T019 | Path jail resolve symlink + họ `git_*` + acceptance runner | `cargo test -p tool-runtime` | chặn `/etc`, symlink escape, `..`, đường qua `/proc/self/...` |
| T020 | Law #3 prompt pin + #11 catalog budget + `tools/prompt_pin.txt` | `cargo run -p xtask -- laws --write` | pin tồn tại ngay khi catalog tồn tại; headroom là số đo, không phải chép |
| T021 | `provider-plane` adapters + router + rustls transport — tự tách row per nhóm adapter trong registry trước khi mở branch | `cargo test -p provider-plane` | một turn native chạy qua direct API; `no data` đúng; gateway đổi model → UI hiện hai id |
| T022 | Law #1 nửa `OS_ALLOWED` hai chiều (nửa `#[cfg]` đã dựng ở T010) + hạ sổ `PANIC_DEBT` của #8 (law đã chạy từ T002) | `cargo run -p xtask -- laws` | unwrap mới → đỏ; xoá unwrap → hạ row cùng commit; cfg ngoài Linux → đỏ; entry `OS_ALLOWED` mà cây không còn cfg tương ứng → đỏ |
| T023 | Ba tool Office pure Rust | `cargo test -p tool-runtime` | round-trip mỗi định dạng mà không cài gì ngoài; một catalog entry mỗi tool |
| T024 | `office_render` drive `soffice` | `cargo test -p tool-runtime` | thiếu `soffice` → từ chối lịch sự, không đỏ gate; write sau card riêng |
| T025 | Nhóm web egress: `fetch`, `web_search`, `youtube_latest` | `cargo test -p tool-runtime` | cả ba qua resolve-once; `EGRESS_TOOLS` đúng bằng danh sách tool mở socket tại commit đó — ba tên ở row này **Mốc: M3** |
| T026 | Năm CLI ACP còn lại + Check sign-in — **một PR per CLI** | `cargo run -p xtask -- verify` | bàn giao nói rõ file/network/conversation thuộc về agent; mỗi backend một trang docs |
| T027 | Ba preset non-ACP — **một PR per preset** | `cargo run -p xtask -- wire-corpus <backend>` | mỗi cái fixture riêng, không cái nào mượn shape ACP |
| T028 | Skills: loader ba tier + `skills/` ngoài crate (**danh tính pack chưa chốt — xin owner trước khi mở branch**) | `cargo test -p runtime` | prefix vẫn byte-stable khi có skill mới ở tier project |
| T029 | Turn engine: run block, loop guard, auto-compact, checkpoint gutter, trần — tự tách row per mảnh trong registry trước khi mở branch | `cargo test -p runtime` | hai edit byte-identical → loop dừng; restore đúng diff đã ghi |
| T030 | `TeamPlanDag` waves + reviewer advisory + read-only worker song song có giới hạn | `cargo test -p runtime` | accept của owner là đường hoàn thành duy nhất |
| T031 | `bench/`: delegated arm + native arm + grader + một baseline + ACP wire tap | `cargo run -p xtask -- verify` | baseline trong repo; mỗi run cite sha + dirty flag **Mốc: M4** |
| T032 | `desktop/src-tauri` + single-instance + dialog → law #6 | `cargo run -p xtask -- laws` | launch lần hai focus app đang chạy; thiếu `single_instance::init` → đỏ |
| T033 | Nối wire thật vào UI đã clone ở T006: card/DAG view + sidebar history + Diagnostics đọc NDJSON qua Tauri commands, bỏ mock + `docs/desktop.md` | `npm --prefix desktop ci && npm --prefix desktop run build` | không bảng nào còn chạy dữ liệu mock của T006; `desktop/src` không chạm fs/shell/secrets; card render từ đúng wire types |
| T034 | Keyboard map + `dev.sh` + `build-sidecar --stage --release` + deb staging | `cargo run -p xtask -- build-sidecar --stage --release` | stdout chỉ là absolute path; thiếu cả hai nguồn sidecar → error |
| T035 | `browse` serve trang trên loopback port + vào `EGRESS_TOOLS` **và** vào danh sách kind không bao giờ auto-approve (§3) — cả hai **cùng commit** hạ tool | `cargo run -p xtask -- verify` | subrequest ngoài origin đã duyệt bị chặn; `browse` qua resolve-once; chưa chứng minh thì tool không bật **Mốc: M5** |
| T036 | MCP: `mcp/` + `mcp/mcp.json`, fingerprint per launch, PID + user namespace, stop verified | `cargo run -p xtask -- verify` | thiếu key `agents` → zero server; namespace fail → từ chối launch |
| T037 | `fuzz/` property targets trên patch/wire/OOXML/URL/path + seed numeric spellings | `timeout 130 cargo run --release -p fuzz -- --seeds-only` | finding đỏ không làm đỏ commit không chạm parser |
| T038 | Multi-writer concurrency — **khoá bởi T031** | chưa có lệnh | `bench/` chứng minh concurrency mua được gì; chưa số thì ở `TODO`, đừng mở branch |
| T039 | `platform.yml` ma trận hai distro + `tools/platform_test_counts.txt` | `cargo run -p xtask -- platform-counts <crate>` | reporting-only trước; pin số **chưa đo**; không job OS khác |
| T040 | `docs/status.md`: mỗi phần sửa trong PR của behaviour tương ứng | `cargo run -p xtask -- verify` | row chỉ `DONE` khi bản exhaustive phủ mọi cap + refusal message + recovery path |

**Một row đang mở tại một thời điểm.** Không có đường tắt song song, kể cả ba row từng được phép chồng nhau (T003, T017, T039): dãy đã xếp theo phụ thuộc nên tới lượt row nào là làm được row đó, và Registry chỉ có một ô `DOING`. Những ràng buộc trước đây phải nói bằng chữ "không song song" giờ là thứ tự ID: handoff phải thành wire type ở **T005** trước khi spawn worker ở **T011**; baseline `bench/` ở **T031** trước multi-writer ở **T038**; law #12/#13 nằm trong commit của chính behaviour mà nó giữ (**T006**, **T007**), law #6 cùng `desktop/src-tauri` ở **T032**. Riêng law #2 thì phần chứng minh đỏ nằm **trong chính commit T032** — không có row riêng cho nó, không có "PR chậm hơn" — nên điều kiện đóng row là `blocking_*` trong command non-async phải được tận mắt thấy đỏ rồi mới xanh; thiếu bước đó thì T032 merge với một luật chưa từng thấy đỏ, và law #14 cấm đúng hình thái ấy. **Hay hỏng:** capture phải chụp đúng lúc backend nói chuyện lần đầu; adapters dựng sau egress gate; free gateway không vô hại. **T021, T026, T027 và T029 không phải một PR:** mỗi nhóm adapter, mỗi backend CLI, mỗi preset wire và mỗi mảnh turn engine phải thành row riêng trong registry trước khi mở branch (một hàng = một branch = một PR — quy ước repo, §3). Chữ "một PR per CLI" trong ô Việc của T026/T027 là mô tả khối lượng, không phải giấy phép nhồi năm PR vào một row — tới lượt, agent tự tách row trong registry (sửa bảng, đánh lại ID liền dãy — vibe §3 bỏ L22/L23 nên không còn cú dừng chờ owner đặt ID) rồi mới mở branch.

| Milestone | Đạt khi |
|---|---|
| M1 | **T014** đóng — một external CLI làm work-unit thật, có lease, có session record |
| M2 | **T017** đóng — không có đường ra ngoài nếu chưa duyệt (native lane) |
| M3 | **T025** đóng — native lane thành phòng verify thật: jail + acceptance + budget có luật giữ |
| M4 | **T031** đóng — đủ backend + team/DAG + baseline; từ đây mới được nói "multi-agent" |
| M5 | **T035** đóng — desktop dùng được hằng ngày; feature mới đáng thêm từ đây |
| M6 | **T036–T040** đóng — MCP + fuzz + platform; multi-writer **chỉ sau số đo** |

Milestone chỉ là mốc đọc được trên dãy ID, không phải một tầng tổ chức: không ai nhận "việc của M3", người ta nhận row đầu tiên chưa `DONE`.

**Năm cái dễ làm sai nhất:** (a) resolve host hai lần — một để quyết định, một để dial; (b) handoff để dạng prompt text → không audit, không law, không bench; (c) mở multi-writer trước khi `bench/` có số; (d) để session record lại sau → mọi con số về sau mô tả đồ giả; (e) nới law #5 cho qua một row lệch cột.

## §7 Cấm riêng của dự án

Cấm chung (push `main`, force-push, merge, xoá branch/file tracked, đổi remote, `git init`, `sudo`, secret và đường dẫn máy, dependency thiếu "yes") là luật của `docs/HOUSE_RULES.md` — L10, L15, L17, L18. Ngoại lệ duy nhất, một lần: **khối Bootstrap §4** — agent chạy; prompt seed §8 là named yes tường minh của owner (`git init`, tạo repo public, seed commit `--allow-empty` + push `main`, thử bật branch protection; `cargo generate-lockfile` ở T001 khi manifest đã có). Ngoại lệ seed-commit một lần này đã ghi trong `HOUSE_RULES_VIBE.md` v1.12 (L10). `sudo` không bao giờ thuộc quyền agent — thiếu system package host thì dừng, in lệnh cho owner tự chạy. Một hàng = một branch = một PR là quy ước repo (§3). Cái gì đã có machine law giữ thì chỉ đứng tên ở bảng §4, không lặp lại thành lệnh cấm thứ hai.

Ba điều chưa law nào chạm tới mà vẫn cấm: chạm sidecar hoặc app đang chạy (kể cả session/progress của một run thật); gọi endpoint tính tiền; hard-code đường dẫn credential của CLI hãng khác thay vì khám phá qua `PATH` và lệnh của chính CLI (§5).

Được phép và bắt buộc: push **branch của task** để mở PR (L10); cài từ lockfile đã commit (`cargo build`, `npm --prefix desktop ci`) — cái cần "yes" là *thêm mới / nâng*; fixture tạm chứng minh đỏ thì tự dọn, không đụng file đã tracked.

## §8 Số còn mở

| Mục | Trạng thái |
|---|---|
| Mọi `rust-version` ở §1 | `protocol` + `xtask` đã đo từ closure root `Cargo.lock` ở **T008**; các crate chưa hạ cánh vẫn **chưa đo** |
| Catalog headroom (cap 520 bytes) · số test nền tảng · `platform_test_counts.txt` | **chưa đo** |
| Quy mô LOC | **chưa đo** — không có số để chép |
| Danh tính skill pack trong `skills/` · schema `mcp/mcp.json` · binary + cờ spawn của ccode · bảng chord | **chưa chốt / chờ owner** |
| Chuỗi label UI | rule đã chốt ở §4: **user-facing tiếng Việt**; mọi nhãn English trong file này là **mockup**, không phải string đích — bản dịch thật chốt ở T033 cùng `docs/desktop.md` |
| Server Python trong `mcp/<server>/` (ngoại lệ law #4) | **chưa chốt / chờ owner** — không yes thì law #4 tuyệt đối, không escape hatch |
| Lease: TTL, đường release, thu hồi khi tiến trình chết | **cơ chế owner chốt 2027-01-02, ghi ở `docs/status.md` §6** — không tin wall-clock một mình: `pid` + start time (hoặc instance token của holder) + `boot_id` + heartbeat + sweep lúc startup; thu hồi ghi event recovery vào record chứ không xoá im lặng. Đơn vị claim vẫn là *file* (dấu hiệu xong T013: "hai unit claim một file → cái thứ hai chờ"), và hệ quả là không có chuyện "cướp" lease — hàng đợi single-writer cấp lại sau khi lease được nhả. **Số giây TTL: chưa đo**, chờ số đo turn dài nhất, không đặt trước con số. T013 cài cơ chế trên kèm case test crash-recovery |
| Office trio (`zip` + `quick-xml` + `office_render`/`soffice`) giữ trong `tool-runtime` hay đẩy ra `mcp/office/` | **chưa chốt / chờ owner** — spec hiện **giữ**: T023/T024 đã nằm trong dãy (trước mốc M3), `zip`/`quick-xml` có trong deps §1, `office_render` có trong danh sách tool §5. Cắt là quyết định thiết kế mới, phải đi kèm xoá hai row + sửa deps §1 + sửa §5, không phải sửa sơ đồ |
| `fuzz` và `desktop/src-tauri` có nằm trong `[workspace] members` hay `exclude` | **chưa chốt / chờ owner** — lưu ý lệnh hiện có ở §4 là `cargo build --release -p fuzz` / `cargo run -p fuzz`; `exclude = ["fuzz"]` làm hai lệnh đó chết, nên nếu exclude thì phải đổi lệnh sang `cargo build --manifest-path fuzz/Cargo.toml`. `desktop/src-tauri` có `Cargo.toml` riêng; webkit/gtk đã là host prereq ở §1 nên CI không phát sinh yêu cầu mới |
| `fuzz/` đứng ngoài `MSRV_CRATES` + `PANIC_TREES` (§4) | **mục mở, chờ owner yes** — fuzz không bị chốt MSRV lẫn panic-path soi; hoặc đưa vào một trong hai set, hoặc ghi rõ vì sao ngoại lệ — không để im lặng |
| npm licence gate cho `desktop/` · `THIRD_PARTY_NOTICES` khi phát hành · `cargo audit`/advisory job | ba **mục mở** ở §8, chờ owner yes; không nằm lại như dòng treo vĩnh viễn. L18 bản vibe **không đòi** production vulnerability audit (audit thuộc bản PRO) — thêm job là quyết định của owner |
| Prototype dựng `desktop/` ở T006 | **đã có** — bản owner đưa vào 2027-01-02, nằm ở `docs/prototype/felinum_v7_6.html` (đường dẫn repo-relative, không phải đường dẫn máy — L15 vẫn nguyên). Số đo trên chính file đó: **29 biến** khai báo trên **57 dòng** khai báo, khớp hai con số từng ghi; kiểm lại ở T006 trước khi pin `@theme` |
| Sàn tối thiểu ba profile ở shape block (`CLI / script` · `UI app (web / desktop)` · `Library / package`): snapshot `--help`, component/e2e cho `desktop/`, docs API của crate publish | **mục mở, chưa có row gate** — luật chung đòi mỗi thứ *hoặc* một lý do skip ghi hẳn ở `AGENTS.md`; spec hiện im lặng cả ba, im lặng không phải skip. Mở **2027-01-01** |
| Exit code | `0` PASS · `1` FAIL · `2` `GATE: SKIP (pre-init)` (§4). Mã khác ngoài ba cái **chưa cấp phát** — định nghĩa tại T002 trước khi code trả về nó |

Mục nào mang chữ `chưa chốt / chờ owner` ở bảng trên là một **mục mở** — ở lại bảng này của spec, **không** phải row trong `docs/TASKS.md` (registry chỉ có bốn cột `ID`, `Task`, `Status`, `Notes/PR` cho task) và không gate nào đọc bảng này. Kẻ trả lời là owner, không phải agent suy hộ — muốn bỏ một kiểm thì ghi lý do skip vào `exceptions` của `AGENTS.md`, im lặng không phải skip.

Prompt seed cho agent mới: owner tạo folder, đặt file này ở `docs/SPEC.md`, rồi gõ `Đọc hết docs/SPEC.md rồi làm theo §4 và §6. Tôi đồng ý chạy Bootstrap một lần: git init, tạo repo public trên GitHub, seed commit --allow-empty + push main, thử bật branch protection; và đồng ý chạy cargo generate-lockfile ở root một lần ngay sau khi T001 dựng Cargo.toml + xtask/Cargo.toml.` — repo chưa bootstrap thì khối Bootstrap §4 là việc đầu tiên; câu "Tôi đồng ý…" là named yes tường minh của owner cho đúng các bước đó, không mở rộng sang task nào khác.
