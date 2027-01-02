import { useState } from "react";
import type { SettingsTab } from "../state/store";
import { useStore } from "../state/store";
import { Icon } from "./Icon";
import { ModalActions, useModal } from "./Overlays";
import { BTN, CARD, GHOST, PRIMARY, SectionTitle, Seg } from "./Ui";

const TABS: [SettingsTab, string][] = [
  ["mcp", "MCP"],
  ["providers", "Nguồn model"],
  ["agents", "Agent ngoài"],
  ["ui", "Giao diện"],
];

export function SettingsPane() {
  const { state, dispatch } = useStore();
  return (
    <section className="stage-flex" style={{ background: "var(--color-bg)" }}>
      <div className="flex h-12 flex-none items-center gap-4 border-b border-line bg-surface px-5">
        <Seg
          value={state.settingsTab}
          options={TABS}
          onChange={(tab) => dispatch({ type: "settingsTab", tab })}
          wrap="flex items-center gap-1.5 overflow-x-auto"
          item="h-8 whitespace-nowrap rounded-lg px-3 text-[13px] font-medium"
          active="bg-surface2 text-ink"
        />
        <button
          type="button"
          className={`${BTN} ml-auto h-8 whitespace-nowrap px-3 text-[12.5px]`}
          onClick={() => dispatch({ type: "mode", mode: state.prevMode })}
        >
          ← Quay lại
        </button>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto p-6">
        <div className="mx-auto max-w-[920px] pb-10">
          {state.settingsTab === "mcp" ? (
            <McpTab />
          ) : state.settingsTab === "providers" ? (
            <ProvidersTab />
          ) : state.settingsTab === "agents" ? (
            <AgentsTab />
          ) : (
            <UiTab />
          )}
        </div>
      </div>
    </section>
  );
}

const ROWS = `${CARD} divide-y divide-line overflow-hidden`;
const ROW = "flex items-center gap-3 px-4 py-3";

function McpTab() {
  const { state, dispatch } = useStore();
  const modal = useModal();

  const toggle = (id: string) => {
    const preset = state.mcp.find((item) => item.id === id);
    if (preset === undefined) {
      return;
    }
    if (!preset.on && preset.warn === true) {
      modal.open(
        <>
          <h3 className="mb-1.5 text-[15.5px] font-semibold">Xác nhận bật {preset.name}</h3>
          <p className="text-[13px] text-dim">
            Preset này hoạt động <strong>ngoài egress gate</strong> và chỉ dùng trong chế độ Solo.
          </p>
          <ModalActions>
            <button
              type="button"
              onClick={modal.close}
              className={`${GHOST} h-8 border px-3 text-[12.5px]`}
            >
              Hủy
            </button>
            <button
              type="button"
              onClick={() => {
                dispatch({ type: "mcpToggle", id });
                modal.close();
                dispatch({ type: "toast", message: `Đã bật ${preset.name}.` });
              }}
              className={`${PRIMARY} h-8 px-3.5 text-[12.5px]`}
            >
              Xác nhận bật
            </button>
          </ModalActions>
        </>,
      );
      return;
    }
    dispatch({ type: "mcpToggle", id });
  };

  return (
    <>
      <SectionTitle
        title="MCP Presets"
        note="Mặc định tắt. Gạt công tắc để bật/tắt nóng."
        action={
          <button
            type="button"
            className={`${BTN} h-8 px-3 text-[12.5px]`}
            onClick={() => {
              dispatch({ type: "mcpAdd" });
              dispatch({ type: "toast", message: "Đã thêm preset MCP." });
            }}
          >
            + Thêm MCP
          </button>
        }
      />
      <div className={ROWS}>
        {state.mcp.map((preset) => (
          <div key={preset.id} className={ROW}>
            <div className="min-w-0 flex-1">
              <div className="text-[13.5px] font-medium">{preset.name}</div>
              <div className="text-[12px] text-faint">{preset.note}</div>
            </div>
            <button
              type="button"
              className={`sw ${preset.on ? "is-on" : ""}`}
              aria-label={preset.name}
              aria-pressed={preset.on}
              onClick={() => toggle(preset.id)}
            />
          </div>
        ))}
      </div>
    </>
  );
}

function ProvidersTab() {
  const { state } = useStore();
  const modal = useModal();
  return (
    <>
      <SectionTitle
        title={`Nguồn model (${state.providers.length})`}
        note="Ưu tiên free/local đứng trước · tự động đồng bộ lên menu Model."
        action={
          <button
            type="button"
            className={`${PRIMARY} h-8 px-3.5 text-[12.5px]`}
            onClick={() => modal.open(<AddProviderForm />)}
          >
            + Thêm nguồn
          </button>
        }
      />
      <div className={`${CARD} overflow-x-auto`}>
        <table className="w-full border-collapse text-left text-[13px]">
          <thead className="bg-surface2 text-faint">
            <tr>
              <th className="px-3.5 py-2 font-semibold">Nguồn</th>
              <th className="px-3.5 py-2 font-semibold">Model</th>
              <th className="px-3.5 py-2 font-semibold">Giá</th>
              <th className="px-3.5 py-2 font-semibold">Ghi chú</th>
            </tr>
          </thead>
          <tbody className="divide-y">
            {state.providers.map((provider) => (
              <tr key={`${provider.name}-${provider.model}`}>
                <td className="px-3.5 py-2 font-medium">{provider.name}</td>
                <td className="mono px-3.5 py-2 text-[12px] text-dim">{provider.model}</td>
                <td
                  className={`mono px-3.5 py-2 text-[12px] ${
                    provider.price.includes("free") ? "text-ok" : "text-faint"
                  }`}
                >
                  {provider.price}
                </td>
                <td className="px-3.5 py-2 text-[12.5px] text-faint">{provider.note}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <p className="mt-3 text-[12px] text-faint">
        Đang chọn: <span className="mono text-dim">{state.activeModel}</span> · đổi ở menu Model trên
        thanh tiêu đề.
      </p>
    </>
  );
}

function AddProviderForm() {
  const { dispatch } = useStore();
  const modal = useModal();
  const [name, setName] = useState("");
  const [model, setModel] = useState("");

  const save = () => {
    if (name.trim() === "" || model.trim() === "") {
      dispatch({ type: "toast", message: "Nhập đủ tên nguồn và Model ID." });
      return;
    }
    dispatch({ type: "providerAdd", name: name.trim(), model: model.trim() });
    modal.close();
  };

  return (
    <>
      <h3 className="mb-1 text-[15.5px] font-semibold">Thêm nguồn model mới</h3>
      <p className="mb-3 text-[12.5px] text-dim">
        Model sẽ xuất hiện ngay trong menu chọn ở thanh tiêu đề.
      </p>
      <input
        autoFocus
        value={name}
        onChange={(event) => setName(event.target.value)}
        placeholder="Tên nguồn (vd: vLLM LAN)"
        className="mb-2.5 h-9 w-full rounded-lg border border-line bg-surface2 px-3 text-[13px] text-ink outline-none"
      />
      <input
        value={model}
        onChange={(event) => setModel(event.target.value)}
        onKeyDown={(event) => event.key === "Enter" && save()}
        placeholder="Model ID (vd: qwen3-14b-local)"
        className="mono mb-1 h-9 w-full rounded-lg border border-line bg-surface2 px-3 text-[12.5px] text-ink outline-none"
      />
      <ModalActions>
        <button
          type="button"
          onClick={modal.close}
          className={`${GHOST} h-8 border px-3 text-[12.5px]`}
        >
          Hủy
        </button>
        <button type="button" onClick={save} className={`${PRIMARY} h-8 px-3.5 text-[12.5px]`}>
          Lưu nguồn
        </button>
      </ModalActions>
    </>
  );
}

function AgentsTab() {
  const { state, dispatch } = useStore();
  const acp = state.agents.filter((agent) => agent.kind === "ACP").length;
  const other = state.agents.length - acp;
  return (
    <>
      <SectionTitle title="Agent ngoài" note={`${acp} ACP + ${other} preset non-ACP.`} />
      <div className={ROWS}>
        {state.agents.map((agent, index) => (
          <div key={agent.name} className={ROW}>
            <div className="min-w-0 flex-1">
              <div className="mono text-[13px] font-medium">
                {agent.name}
                <span className="ml-1 rounded border border-line px-1.5 py-0.5 text-[11px] font-normal text-faint">
                  {agent.kind}
                </span>
              </div>
              <div className="text-[12px] text-faint">{agent.status}</div>
            </div>
            <button
              type="button"
              className={`${BTN} h-7 px-3`}
              onClick={() => dispatch({ type: "agentCheck", index })}
            >
              Kiểm tra đăng nhập
            </button>
          </div>
        ))}
      </div>
      <p className="mt-3 text-[12px] text-faint">
        Agent ngoài chạy ở lane riêng: <span className="mono">jail: non-enforced</span> ·{" "}
        <span className="mono">egress: provider-managed</span>.
      </p>
    </>
  );
}

function UiTab() {
  const { state, dispatch } = useStore();
  const modal = useModal();
  return (
    <>
      <SectionTitle
        title="Giao diện & dữ liệu mẫu"
        note="Chế độ sáng dùng nền xám trung tính và thẻ trắng."
      />
      <div className="mb-5 grid gap-3 sm:grid-cols-2">
        {(["dark", "light"] as const).map((theme) => (
          <button
            key={theme}
            type="button"
            onClick={() => dispatch({ type: "theme", theme })}
            className={`${CARD} p-4 text-left ${
              state.theme === theme ? "border-accent" : "border-line"
            }`}
          >
            <div className="mb-1 font-semibold">{theme === "dark" ? "Tối" : "Sáng"}</div>
            <div className="text-[12.5px] text-dim">
              {theme === "dark"
                ? "Dịu mắt khi đọc mã nguồn dài."
                : "Trung tính sắc nét, không ám vàng."}
            </div>
          </button>
        ))}
      </div>

      <div className={`${CARD} mb-5 flex flex-wrap items-center justify-between gap-3 p-4`}>
        <div>
          <div className="text-[13.5px] font-medium">Độ rộng ngăn Tệp &amp; Diff</div>
          <div className="text-[12px] text-faint">Chỉ áp dụng cho phiên đang chạy.</div>
        </div>
        <Seg
          value={state.drawerSize}
          options={[
            ["compact", "Gọn"],
            ["wide", "Rộng"],
            ["full", "Toàn cảnh"],
          ]}
          onChange={(size) => {
            dispatch({ type: "drawerSize", size });
            dispatch({ type: "drawer", open: true });
            dispatch({ type: "toast", message: "Đã cập nhật độ rộng ngăn bên." });
          }}
          wrap="flex items-center gap-0.5 rounded-lg border border-line bg-surface2 p-0.5 text-[12px]"
          item="rounded px-2.5 py-1 font-medium"
          active="bg-surface text-ink shadow-[0_1px_2px_rgb(0_0_0/0.12)]"
        />
      </div>

      <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-danger bg-surface p-4">
        <div>
          <div className="text-[13.5px] font-medium text-danger">Đặt lại dữ liệu mẫu</div>
          <div className="text-[12px] text-faint">
            Mọi phiên, ghi chú dòng, nguồn model tùy chỉnh và trạng thái MCP quay về mặc định.
          </div>
        </div>
        <button
          type="button"
          className="h-8 rounded-lg border border-danger px-3 text-[12.5px] font-medium text-danger"
          onClick={() =>
            modal.open(
              <>
                <h3 className="mb-1.5 text-[15.5px] font-semibold">Đặt lại dữ liệu mẫu?</h3>
                <p className="text-[13px] text-dim">
                  Toàn bộ trạng thái đang hiển thị sẽ quay về bản clone ban đầu.
                </p>
                <ModalActions>
                  <button
                    type="button"
                    onClick={modal.close}
                    className={`${GHOST} h-8 border px-3 text-[12.5px]`}
                  >
                    Hủy
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      dispatch({ type: "reset" });
                      modal.close();
                    }}
                    className={`${PRIMARY} h-8 bg-danger px-3.5 text-[12.5px]`}
                  >
                    Xác nhận đặt lại
                  </button>
                </ModalActions>
              </>,
            )
          }
        >
          Đặt lại dữ liệu mẫu
        </button>
      </div>
      <p className="mt-4 flex items-center gap-1.5 text-[12px] text-faint">
        <Icon id="i-shield" size="xs" />
        Bản clone không đọc đĩa, không gọi shell, không giữ secret — mọi số liệu đến từ fixture.
      </p>
    </>
  );
}
