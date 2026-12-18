import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Plus, Trash2 } from "lucide-react";
import type { AppDetection, AppProfileRule, DeviceSettingsSnapshot, InstalledApp } from "../types";
import type { TRANSLATIONS } from "../i18n";
import { Segmented } from "./ui";

interface Props {
  deviceName: string;
  settings: DeviceSettingsSnapshot;
  rules: AppProfileRule[];
  daemonConnected: boolean;
  saving: boolean;
  t: (typeof TRANSLATIONS)["en" | "ar"];
  save: (action: () => Promise<unknown>) => void;
}

const FIELD =
  "text-[13px] px-3 py-1.5 rounded-lg bg-black/[0.04] dark:bg-white/[0.06] border border-black/[0.08] dark:border-white/[0.1] outline-none focus:border-[#007AFF]";

function AppPicker({
  id,
  apps,
  value,
  placeholder,
  onChange,
}: {
  id: string;
  apps: InstalledApp[];
  value: string;
  placeholder: string;
  onChange: (name: string) => void;
}) {
  const [open, setOpen] = useState(false);
  const search = value.trim().toLowerCase();
  const exact = apps.some((a) => a.name.toLowerCase() === search);
  const shown = exact ? apps : apps.filter((a) => a.name.toLowerCase().includes(search));

  return (
    <div
      className="relative flex-1 min-w-0"
      onBlur={(e) => !e.currentTarget.contains(e.relatedTarget) && setOpen(false)}
      onKeyDown={(e) => e.key === "Escape" && setOpen(false)}
    >
      <input
        id={id}
        type="text"
        autoComplete="off"
        value={value}
        placeholder={placeholder}
        onChange={(e) => {
          onChange(e.target.value);
          setOpen(true);
        }}
        onClick={() => setOpen(true)}
        className={`${FIELD} w-full`}
      />
      {open && shown.length > 0 && (
        <div
          // Keeps the focus in the text field, which would otherwise close the menu before the click
          onMouseDown={(e) => e.preventDefault()}
          className="absolute start-0 bottom-full mb-1.5 w-full max-h-56 overflow-y-auto z-40 rounded-xl bg-white dark:bg-[#2C2C2E] border border-black/[0.1] dark:border-white/[0.14] shadow-xl py-1"
        >
          {shown.map((app) => (
            <button
              key={`${app.name}-${app.app_match}`}
              type="button"
              onClick={() => {
                onChange(app.name);
                setOpen(false);
              }}
              className="w-full px-3 py-1.5 text-start text-[12.5px] truncate hover:bg-black/[0.05] dark:hover:bg-white/[0.08] focus:bg-black/[0.05] dark:focus:bg-white/[0.08] outline-none cursor-pointer"
            >
              {app.name}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

export function PerAppRules({ deviceName, settings, rules, daemonConnected, saving, t, save }: Props) {
  const dpiInfo = settings.dpi;
  const hasFn = settings.fn_inverted !== null;

  const [apps, setApps] = useState<InstalledApp[]>([]);
  const [detection, setDetection] = useState<AppDetection>("all");
  const [appName, setAppName] = useState("");
  const [dpi, setDpi] = useState(dpiInfo?.current ?? 1000);
  // Start with the opposite of the current mode: that is what a rule is for
  const [mediaKeys, setMediaKeys] = useState(!settings.fn_inverted);

  useEffect(() => {
    invoke<InstalledApp[]>("list_apps").then(setApps, () => {});
    invoke<AppDetection>("app_detection").then(setDetection, () => {});
  }, []);

  const nameOf = useMemo(() => {
    const names = new Map(apps.map((a) => [a.app_match, a.name]));
    return (match: string) => names.get(match) ?? match;
  }, [apps]);

  if (!dpiInfo && !hasFn) return null;

  const describe = (rule: AppProfileRule) =>
    [
      rule.settings.dpi ? `${rule.settings.dpi} DPI` : null,
      rule.settings.fn_inverted == null ? null : rule.settings.fn_inverted ? t.ruleMediaKeys : t.ruleFnKeys,
    ]
      .filter(Boolean)
      .join(" · ");

  const add = () => {
    const typed = appName.trim();
    if (!typed) return;
    const app = apps.find((a) => a.name.toLowerCase() === typed.toLowerCase());
    save(async () => {
      await invoke("add_app_rule", {
        deviceName,
        appMatch: app?.app_match ?? typed,
        dpi: dpiInfo ? dpi : null,
        fnInverted: hasFn ? mediaKeys : null,
      });
      setAppName("");
    });
  };

  const enable = () =>
    save(async () => setDetection(await invoke<AppDetection>("enable_app_detection")));

  const notice = !daemonConnected
    ? t.rulesNeedDaemon
    : {
        all: null,
        gnome_x11_only: t.rulesNeedExtension,
        extensions_off: t.rulesExtensionsOff,
        needs_login: t.rulesNeedLogin,
        x11_only: t.rulesX11Only,
      }[detection];

  return (
    <section id="per-app" className="space-y-2">
      <div>
        <h2 className="px-1 text-[12px] font-semibold uppercase tracking-wide text-[#86868B]">{t.rulesTitle}</h2>
        <p className="px-1 text-[12px] text-[#86868B]">{dpiInfo ? t.rulesExampleMouse : t.rulesExampleKeyboard}</p>
      </div>

      {notice && (
        <div className="px-4 py-3 rounded-xl bg-[#FF9500]/10 border border-[#FF9500]/25 flex items-center justify-between gap-4 text-[12.5px] text-[#9A5B00] dark:text-[#FFD60A]">
          <span>{notice}</span>
          {daemonConnected && (detection === "gnome_x11_only" || detection === "extensions_off") && (
            <button
              type="button"
              disabled={saving}
              onClick={enable}
              className="shrink-0 px-3.5 py-1.5 rounded-lg bg-[#007AFF] text-white font-medium hover:opacity-90 transition cursor-pointer disabled:opacity-50"
            >
              {t.rulesTurnOn}
            </button>
          )}
        </div>
      )}

      <div className="rounded-2xl bg-white dark:bg-[#242426] border border-black/[0.08] dark:border-white/[0.1] divide-y divide-black/[0.06] dark:divide-white/[0.08]">
        {rules.map((rule) => (
          <div key={rule.app_match} className="px-4 py-3 flex items-center justify-between gap-3">
            <span className="text-[13.5px] font-medium truncate">{nameOf(rule.app_match)}</span>
            <div className="flex items-center gap-2 shrink-0 text-[12.5px]">
              <span className="text-[#86868B]">{describe(rule)}</span>
              <button
                type="button"
                aria-label="Delete rule"
                disabled={saving}
                onClick={() => save(() => invoke("remove_app_rule", { deviceName, appMatch: rule.app_match }))}
                className="p-1 rounded-md text-[#86868B] hover:text-[#FF3B30] hover:bg-[#FF3B30]/10 transition cursor-pointer disabled:opacity-50"
              >
                <Trash2 className="w-3.5 h-3.5" />
              </button>
            </div>
          </div>
        ))}

        <div className="px-4 py-3.5 space-y-3 text-[13px]">
          <div className="flex items-center gap-3">
            {/* Not around the picker: a click in its menu would count as a click on the text field */}
            <label htmlFor="rule-app" className="w-36 shrink-0">{t.ruleWhen}</label>
            <AppPicker id="rule-app" apps={apps} value={appName} placeholder={t.ruleChooseApp} onChange={setAppName} />
          </div>

          {dpiInfo && (
            <label className="flex items-center gap-3">
              <span className="w-36 shrink-0">{t.ruleDpi}</span>
              <input
                type="range"
                min={dpiInfo.min}
                max={dpiInfo.max}
                step={dpiInfo.step}
                value={dpi}
                onChange={(e) => setDpi(Number(e.target.value))}
                className="flex-1 accent-[#007AFF] cursor-pointer"
              />
              <span dir="ltr" className="w-20 text-end font-semibold text-[#007AFF] dark:text-[#0A84FF]">
                {dpi} DPI
              </span>
            </label>
          )}

          {hasFn && (
            <div className="flex items-center gap-3">
              <span className="w-36 shrink-0">{t.ruleFn}</span>
              <Segmented
                value={mediaKeys}
                options={[
                  { value: true, label: t.ruleMediaKeys },
                  { value: false, label: t.ruleFnKeys },
                ]}
                onChange={setMediaKeys}
              />
            </div>
          )}

          <div className="flex justify-end">
            <button
              type="button"
              disabled={saving || !appName.trim()}
              onClick={add}
              className="inline-flex items-center gap-1 px-3.5 py-1.5 rounded-lg bg-[#007AFF] text-white text-[12.5px] font-medium hover:opacity-90 transition cursor-pointer disabled:opacity-40"
            >
              <Plus className="w-3.5 h-3.5" /> {t.addRule}
            </button>
          </div>
        </div>
      </div>
    </section>
  );
}
