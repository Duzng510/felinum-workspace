import type { ReactNode } from "react";
import { Icon } from "./Icon";

export const CARD = "rounded-xl border border-line bg-surface";
export const BTN =
  "rounded-lg border border-line bg-surface2 text-[12px] font-medium text-ink transition-colors hover:border-accent";
export const GHOST =
  "rounded-lg border border-line bg-surface2 text-dim transition-colors hover:text-ink";
export const PRIMARY = "rounded-lg bg-accent font-medium text-white transition-all hover:brightness-110";
export const LABEL = "text-[11px] font-semibold uppercase tracking-wider text-faint";

export function PrimaryBtn({
  children,
  onClick,
  className = "",
  title,
}: {
  children: ReactNode;
  onClick?: () => void;
  className?: string;
  title?: string;
}) {
  return (
    <button type="button" title={title} onClick={onClick} className={`${PRIMARY} ${className}`.trim()}>
      {children}
    </button>
  );
}

export function GhostBtn({
  children,
  onClick,
  className = "",
  title,
  disabled,
}: {
  children: ReactNode;
  onClick?: () => void;
  className?: string;
  title?: string;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      title={title}
      disabled={disabled}
      onClick={onClick}
      className={`${GHOST} ${className}`.trim()}
    >
      {children}
    </button>
  );
}

export function Dot({ color }: { color: string }) {
  return <span className={`h-1.5 w-1.5 flex-none rounded-full ${color}`} />;
}

export function Seg<T extends string>({
  value,
  options,
  onChange,
  wrap = "grid grid-cols-2 p-0.5 rounded-lg border border-line bg-surface2",
  item = "h-7 rounded-md text-[12.5px] font-medium transition-all",
  active = "bg-accent text-white",
}: {
  value: T;
  options: [T, ReactNode][];
  onChange: (next: T) => void;
  wrap?: string;
  item?: string;
  active?: string;
}) {
  return (
    <div className={wrap}>
      {options.map(([key, label]) => (
        <button
          key={key}
          type="button"
          onClick={() => onChange(key)}
          className={`${item} ${
            key === value ? active : "bg-transparent text-dim hover:text-ink"
          }`}
        >
          {label}
        </button>
      ))}
    </div>
  );
}

export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}

export function Field({ label, value, mono = true }: { label: string; value: ReactNode; mono?: boolean }) {
  return (
    <div className="flex items-start justify-between gap-3 text-[12px]">
      <span className="flex-none text-faint">{label}</span>
      <span className={`${mono ? "mono" : ""} min-w-0 text-right text-ink`}>{value}</span>
    </div>
  );
}

export function SectionTitle({
  title,
  note,
  action,
}: {
  title: string;
  note?: string;
  action?: ReactNode;
}) {
  return (
    <div className="mb-3 flex flex-wrap items-end justify-between gap-2">
      <div>
        <h2 className="text-[16px] font-semibold">{title}</h2>
        {note === undefined ? null : <p className="text-[13px] text-dim">{note}</p>}
      </div>
      {action ?? null}
    </div>
  );
}

export function IconBtn({
  id,
  onClick,
  title,
  className = "h-8 w-8 grid place-items-center",
  label,
}: {
  id: string;
  onClick?: () => void;
  title: string;
  className?: string;
  label?: string;
}) {
  return (
    <button
      type="button"
      title={title}
      aria-label={label ?? title}
      onClick={onClick}
      className={`${GHOST} border ${className}`}
    >
      <Icon id={id} />
    </button>
  );
}
