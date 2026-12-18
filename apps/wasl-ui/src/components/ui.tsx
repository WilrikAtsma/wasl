import type { ReactNode } from "react";
import type { LucideIcon } from "lucide-react";

export function Toggle({
  checked,
  label,
  onChange,
  disabled,
}: {
  checked: boolean;
  label: string;
  onChange: (next: boolean) => void;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={`w-10 h-6 shrink-0 rounded-full p-0.5 transition-colors cursor-pointer disabled:opacity-50 flex items-center ${
        checked ? "bg-[#34C759] justify-end" : "bg-black/[0.15] dark:bg-white/[0.18] justify-start"
      }`}
    >
      <span className="w-5 h-5 rounded-full bg-white shadow-sm transition-transform" />
    </button>
  );
}

export function Segmented<T extends string | number | boolean>({
  value,
  options,
  disabled,
  onChange,
}: {
  value: T;
  options: { value: T; label: string }[];
  disabled?: boolean;
  onChange: (next: T) => void;
}) {
  return (
    <div className="inline-flex shrink-0 p-0.5 rounded-lg bg-black/[0.06] dark:bg-white/[0.08]">
      {options.map((option) => (
        <button
          key={String(option.value)}
          type="button"
          aria-pressed={option.value === value}
          disabled={disabled}
          onClick={() => option.value !== value && onChange(option.value)}
          className={`px-3 py-1 rounded-md text-[12px] font-medium cursor-pointer ${
            option.value === value ? "bg-white dark:bg-[#3A3A3C] shadow-sm" : "text-[#86868B]"
          }`}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
}

export function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="space-y-2">
      <h2 className="px-1 text-[12px] font-semibold uppercase tracking-wide text-[#86868B]">{title}</h2>
      <div className="rounded-2xl bg-white dark:bg-[#242426] border border-black/[0.06] dark:border-white/[0.08] divide-y divide-black/[0.06] dark:divide-white/[0.07]">
        {children}
      </div>
    </section>
  );
}

/** One setting: what it is, what it does in plain words, and its control. */
export function SettingRow({
  icon: Icon,
  title,
  help,
  control,
  children,
}: {
  icon: LucideIcon;
  title: string;
  help: string;
  control?: ReactNode;
  children?: ReactNode;
}) {
  return (
    <div className="px-4 py-3.5 space-y-2.5">
      <div className="flex items-center gap-3.5">
        <span className="w-9 h-9 shrink-0 rounded-lg flex items-center justify-center bg-[#007AFF]/10 text-[#007AFF] dark:text-[#4DA3FF]">
          <Icon className="w-[18px] h-[18px]" />
        </span>
        <div className="flex-1 min-w-0">
          <div className="text-[13.5px] font-medium">{title}</div>
          <div className="text-[12px] text-[#86868B]">{help}</div>
        </div>
        {control}
      </div>
      {children}
    </div>
  );
}
