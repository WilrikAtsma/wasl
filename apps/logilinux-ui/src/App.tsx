import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  AlertTriangle,
  BatteryCharging,
  BatteryFull,
  BatteryLow,
  BatteryMedium,
  BatteryWarning,
  Bluetooth,
  Check,
  ChevronDown,
  Copy,
  Keyboard,
  Moon,
  Mouse,
  Plus,
  RefreshCw,
  RotateCcw,
  Sun,
  Trash2,
  Usb,
  X,
  Zap,
} from "lucide-react";
import type {
  DashboardPayload,
  DeviceProfile,
  DeviceSettingsSnapshot,
  DeviceView,
  GestureMappings,
  RemapAction,
} from "./types";
import { DeviceIllustration } from "./components/DeviceIllustration";
import { TRANSLATIONS, type Lang } from "./i18n";

function getBatteryAccent(percent: number, level: string) {
  if ((percent >= 0 && percent <= 15) || level.toLowerCase() === "critical") {
    return {
      text: "text-[#FF3B30] dark:text-[#FF453A]",
      bar: "bg-[#FF3B30] dark:bg-[#FF453A]",
      critical: true,
    };
  }
  if ((percent >= 0 && percent <= 35) || level.toLowerCase() === "low") {
    return {
      text: "text-[#FF9500] dark:text-[#FF9F0A]",
      bar: "bg-[#FF9500] dark:bg-[#FF9F0A]",
      critical: false,
    };
  }
  return {
    text: "text-[#34C759] dark:text-[#30D158]",
    bar: "bg-[#34C759] dark:bg-[#30D158]",
    critical: false,
  };
}

function BatteryGlyph({ percent, charging }: { percent: number; charging: string }) {
  const isCharging =
    charging.toLowerCase().includes("charging") &&
    !charging.toLowerCase().includes("discharging");
  if (isCharging) return <BatteryCharging className="w-4 h-4 text-[#34C759] dark:text-[#30D158]" />;
  if (percent >= 0 && percent <= 15) return <BatteryWarning className="w-4 h-4 text-[#FF3B30] dark:text-[#FF453A]" />;
  if (percent >= 0 && percent <= 40) return <BatteryLow className="w-4 h-4 text-[#FF9500] dark:text-[#FF9F0A]" />;
  if (percent >= 0 && percent <= 75) return <BatteryMedium className="w-4 h-4 text-[#007AFF] dark:text-[#0A84FF]" />;
  return <BatteryFull className="w-4 h-4 text-[#34C759] dark:text-[#30D158]" />;
}

function AppleToggle({
  checked,
  onChange,
  disabled,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={`w-10 h-6 rounded-full p-0.5 transition-colors cursor-pointer disabled:opacity-50 flex items-center ${
        checked ? "bg-[#34C759] justify-end" : "bg-black/[0.15] dark:bg-white/[0.18] justify-start"
      }`}
    >
      <span className="w-5 h-5 rounded-full bg-white shadow-sm transition-transform" />
    </button>
  );
}

function getControlName(cid: number, index: number, fallbackPrefix: string): string {
  const known: Record<number, string> = {
    // MX Master 3 mouse buttons
    80: "Left Button",
    81: "Right Button",
    82: "Middle Button",
    83: "Back Button",
    86: "Forward Button",
    195: "Gesture Button",
    196: "Wheel Mode Shift",
    215: "SmartShift Virtual",
    253: "Thumb Wheel",
    // Signature Slim Solar+ K980 F-row & special keys
    111: "Screen Lock",
    199: "Brightness Down (F1)",
    200: "Brightness Up (F2)",
    224: "Task View / App Switch (F3)",
    228: "Previous Track",
    229: "Play / Pause",
    230: "Next Track",
    231: "Mute Audio",
    232: "Volume Down",
    233: "Volume Up",
    259: "Emoji Picker",
    264: "Mute Microphone",
    265: "Dictation",
    266: "Video On / Off",
    278: "Calculator",
    280: "Search",
    281: "Home",
    282: "Page Up",
    283: "Print Screen / Snip",
    284: "Context Menu",
    419: "Action Key",
    428: "AI Launch Key",
    429: "Show Desktop",
    430: "Settings",
  };
  return known[cid] ?? `${fallbackPrefix} #${index + 1}`;
}

interface FormattedError {
  code: string;
  message: string;
  raw: string;
}

function formatUserError(raw: string): FormattedError {
  const lower = raw.toLowerCase();
  if (lower.includes("permission denied")) {
    return {
      code: "ERR-IO-PERM",
      message: "Device permission denied. Make sure udev rules are installed and reload udev.",
      raw,
    };
  }
  if (lower.includes("timed out")) {
    return {
      code: "ERR-HIDPP-TIMEOUT",
      message: "The device did not respond in time. Wake the device and try again.",
      raw,
    };
  }
  const hexMatch = raw.match(/\(0x([0-9a-fA-F]{2})\)/);
  if (hexMatch) {
    return {
      code: `ERR-HIDPP-${hexMatch[1].toUpperCase()}`,
      message: "The device firmware rejected this command. Another Logitech tool may be interfering.",
      raw,
    };
  }
  return {
    code: "ERR-DEVICE",
    message: "An unexpected device communication error occurred.",
    raw,
  };
}

function ActionMenu({
  value,
  options,
  disabled,
  onSelect,
}: {
  value: string;
  options: { label: string; value: string }[];
  disabled?: boolean;
  onSelect: (val: string) => void;
}) {
  const [open, setOpen] = useState(false);
  const current = options.find((o) => o.value === value) ?? options[0];

  return (
    <div className="relative">
      <button
        type="button"
        disabled={disabled}
        onClick={() => setOpen((o) => !o)}
        className="min-w-[175px] flex items-center justify-between gap-2 text-[12.5px] font-medium px-3 py-1.5 rounded-lg bg-[#F2F2F7] hover:bg-[#E5E5EA] text-[#1D1D1F] dark:bg-[#2C2C2E] dark:hover:bg-[#3A3A3C] dark:text-[#F5F5F7] border border-black/[0.08] dark:border-white/[0.12] transition cursor-pointer disabled:opacity-50"
      >
        <span className="truncate">{current?.label}</span>
        <ChevronDown className="w-3.5 h-3.5 opacity-60 shrink-0" />
      </button>

      {open && (
        <>
          <div className="fixed inset-0 z-30" onClick={() => setOpen(false)} />
          <div className="absolute end-0 mt-1.5 w-56 max-h-64 overflow-y-auto z-40 rounded-xl bg-white dark:bg-[#2C2C2E] border border-black/[0.1] dark:border-white/[0.14] shadow-xl py-1">
            {options.map((opt) => {
              const active = opt.value === value;
              return (
                <button
                  key={opt.value}
                  type="button"
                  onClick={() => {
                    setOpen(false);
                    onSelect(opt.value);
                  }}
                  className={`w-full px-3 py-2 text-start text-[12.5px] flex items-center justify-between gap-2 transition cursor-pointer ${
                    active
                      ? "bg-[#007AFF] text-white font-medium"
                      : "text-[#1D1D1F] dark:text-[#F5F5F7] hover:bg-black/[0.05] dark:hover:bg-white/[0.08]"
                  }`}
                >
                  <span className="truncate">{opt.label}</span>
                  {active && <Check className="w-3.5 h-3.5 shrink-0" />}
                </button>
              );
            })}
          </div>
        </>
      )}
    </div>
  );
}

export default function App() {
  const [data, setData] = useState<DashboardPayload | null>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [settingsById, setSettingsById] = useState<Record<string, DeviceSettingsSnapshot>>({});
  const [profileByName, setProfileByName] = useState<Record<string, DeviceProfile>>({});
  const [controls, setControls] = useState<DeviceSettingsSnapshot["controls"]>([]);
  const [controlsLoading, setControlsLoading] = useState(false);
  const [loading, setLoading] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [saving, setSaving] = useState(false);
  const [toast, setToast] = useState<string | null>(null);
  const [error, setError] = useState<FormattedError | null>(null);
  const [copiedError, setCopiedError] = useState(false);
  const [tab, setTab] = useState<"settings" | "buttons" | "diagnostics">("settings");
  const [dark, setDark] = useState<boolean>(() => {
    const saved = localStorage.getItem("logilinux.theme");
    return saved ? saved === "dark" : true;
  });
  const [lang, setLang] = useState<Lang>(() => {
    const saved = localStorage.getItem("logilinux.lang");
    return saved === "ar" ? "ar" : "en";
  });
  const [undoFn, setUndoFn] = useState<(() => Promise<void>) | null>(null);
  const [newAppMatch, setNewAppMatch] = useState("");
  const [customCmdCid, setCustomCmdCid] = useState<number | null>(null);
  const [customCmdText, setCustomCmdText] = useState("");

  const t = TRANSLATIONS[lang];

  useEffect(() => {
    document.documentElement.classList.toggle("dark", dark);
    localStorage.setItem("logilinux.theme", dark ? "dark" : "light");
  }, [dark]);

  useEffect(() => {
    document.documentElement.dir = lang === "ar" ? "rtl" : "ltr";
    document.documentElement.lang = lang;
    localStorage.setItem("logilinux.lang", lang);
  }, [lang]);

  const showToast = (msg: string) => {
    setToast(msg);
    window.setTimeout(() => setToast(null), 2200);
  };

  const load = useCallback(async (mode: "initial" | "manual" | "auto") => {
    try {
      setError(null);
      if (mode === "manual") setRefreshing(true);
      else if (mode === "initial") setLoading(true);

      const cmd = mode === "manual" ? "refresh_dashboard" : "get_dashboard_state";
      const payload = await invoke<DashboardPayload>(cmd);
      setData(payload);
      setSelectedId((prev) => {
        if (prev && payload.devices.some((d) => d.id === prev)) return prev;
        return payload.devices[0]?.id ?? null;
      });
    } catch (err) {
      if (mode !== "auto") {
        setError(formatUserError(err instanceof Error ? err.message : String(err)));
      }
    } finally {
      setLoading(false);
      setRefreshing(false);
    }
  }, []);

  useEffect(() => {
    void load("initial");
    const timer = window.setInterval(() => {
      void load("auto");
    }, 15000);
    return () => window.clearInterval(timer);
  }, [load]);

  const selectedDevice: DeviceView | null = useMemo(() => {
    if (!data?.devices.length) return null;
    return data.devices.find((d) => d.id === selectedId) ?? data.devices[0];
  }, [data, selectedId]);

  const settings = selectedDevice ? (settingsById[selectedDevice.id] ?? null) : null;
  const profile = selectedDevice ? (profileByName[selectedDevice.name] ?? null) : null;

  const setSettings = useCallback(
    (updater: (prev: DeviceSettingsSnapshot | null) => DeviceSettingsSnapshot | null) => {
      if (!selectedDevice) return;
      setSettingsById((prevMap) => {
        const next = updater(prevMap[selectedDevice.id] ?? null);
        if (!next) return prevMap;
        return { ...prevMap, [selectedDevice.id]: next };
      });
    },
    [selectedDevice]
  );

  const loadDeviceDetails = useCallback(async (dev: DeviceView | null) => {
    if (!dev) return;
    try {
      const [s, p] = await Promise.all([
        invoke<DeviceSettingsSnapshot>("get_device_settings", { deviceId: dev.id }),
        invoke<DeviceProfile>("get_device_profile", { deviceName: dev.name }),
      ]);
      setSettingsById((prev) => {
        const old = prev[dev.id];
        return {
          ...prev,
          [dev.id]: {
            dpi: s.dpi ?? old?.dpi ?? null,
            smart_shift: s.smart_shift ?? old?.smart_shift ?? null,
            hires_wheel: s.hires_wheel ?? old?.hires_wheel ?? null,
            thumb_wheel: s.thumb_wheel ?? old?.thumb_wheel ?? null,
            solar: s.solar ?? old?.solar ?? null,
            fn_inverted: s.fn_inverted !== null ? s.fn_inverted : (old?.fn_inverted ?? null),
            host_info: s.host_info ?? old?.host_info ?? null,
            os_platform: s.os_platform !== null ? s.os_platform : (old?.os_platform ?? null),
            controls: s.controls.length ? s.controls : (old?.controls ?? []),
          },
        };
      });
      setProfileByName((prev) => ({ ...prev, [dev.name]: p }));
    } catch {
      // keep cached state if transient
    }
  }, []);

  useEffect(() => {
    setUndoFn(null);
    setControls([]);
    void loadDeviceDetails(selectedDevice);
  }, [selectedDevice?.id, loadDeviceDetails]);

  useEffect(() => {
    if (tab !== "buttons" || !selectedDevice) return;
    let cancelled = false;
    setControlsLoading(true);
    invoke<DeviceSettingsSnapshot["controls"]>("get_device_controls", {
      deviceId: selectedDevice.id,
    })
      .then((list) => {
        if (!cancelled) setControls(list);
      })
      .catch(() => {
        if (!cancelled) setControls([]);
      })
      .finally(() => {
        if (!cancelled) setControlsLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [tab, selectedDevice?.id]);

  const runWrite = async (action: () => Promise<void>, undo?: () => Promise<void>) => {
    try {
      setSaving(true);
      setError(null);
      await action();
      if (undo) setUndoFn(() => undo);
      await loadDeviceDetails(selectedDevice);
      showToast(t.savedToast);
    } catch (err) {
      setError(formatUserError(err instanceof Error ? err.message : String(err)));
    } finally {
      setSaving(false);
    }
  };

  const hasSolar = useMemo(
    () => selectedDevice?.features.some((f) => f.id === 0x4303 || f.id === 0x4301) ?? false,
    [selectedDevice]
  );

  const batAccent = selectedDevice
    ? getBatteryAccent(selectedDevice.battery_percent, selectedDevice.battery_level)
    : getBatteryAccent(100, "");

  const translateCharging = (raw: string) => t.chargingStates[raw] ?? raw;
  const translateLevel = (raw: string) => t.batteryLevels[raw] ?? raw;
  const translateBus = (raw: string) => t.busNames[raw] ?? raw;
  const translateKind = (raw: string) => t.deviceKinds[raw] ?? raw;

  const PRESET_ACTIONS: { label: string; value: string; action: RemapAction }[] = [
    { label: t.actionDefault, value: "default", action: { type: "default" } },
    { label: t.actionOpenGemini, value: "gemini", action: { type: "command", cmd: "xdg-open https://gemini.google.com" } },
    { label: t.actionCopy, value: "copy", action: { type: "key_combo", keys: ["Ctrl", "C"] } },
    { label: t.actionPaste, value: "paste", action: { type: "key_combo", keys: ["Ctrl", "V"] } },
    { label: t.actionUndo, value: "undo", action: { type: "key_combo", keys: ["Ctrl", "Z"] } },
    { label: t.actionBack, value: "back", action: { type: "key_combo", keys: ["Back"] } },
    { label: t.actionForward, value: "forward", action: { type: "key_combo", keys: ["Forward"] } },
    { label: t.actionPlayPause, value: "playpause", action: { type: "key_combo", keys: ["PlayPause"] } },
    { label: t.actionNextTrack, value: "next", action: { type: "key_combo", keys: ["Next"] } },
    { label: t.actionPrevTrack, value: "prev", action: { type: "key_combo", keys: ["Prev"] } },
    { label: t.actionVolUp, value: "volup", action: { type: "key_combo", keys: ["VolumeUp"] } },
    { label: t.actionVolDown, value: "voldown", action: { type: "key_combo", keys: ["VolumeDown"] } },
    { label: t.actionMute, value: "mute", action: { type: "key_combo", keys: ["Mute"] } },
    { label: t.actionLockScreen, value: "lock", action: { type: "key_combo", keys: ["Super", "L"] } },
    { label: t.actionShowDesktop, value: "desktop", action: { type: "key_combo", keys: ["Super", "D"] } },
    { label: t.actionWorkspaceLeft, value: "wsleft", action: { type: "key_combo", keys: ["Ctrl", "Alt", "Left"] } },
    { label: t.actionWorkspaceRight, value: "wsright", action: { type: "key_combo", keys: ["Ctrl", "Alt", "Right"] } },
    { label: t.actionCustomCmd, value: "custom", action: { type: "command", cmd: "" } },
  ];

  const actionKey = (a?: RemapAction): string => {
    if (!a || a.type === "default") return "default";
    if (a.type === "command") {
      if (a.cmd === "xdg-open https://gemini.google.com") return "gemini";
      return "custom";
    }
    if (a.type === "key_combo") {
      const k = a.keys.join("+").toLowerCase();
      if (k === "ctrl+c") return "copy";
      if (k === "ctrl+v") return "paste";
      if (k === "ctrl+z") return "undo";
      if (k === "back") return "back";
      if (k === "forward") return "forward";
      if (k === "playpause") return "playpause";
      if (k === "next") return "next";
      if (k === "prev") return "prev";
      if (k === "volumeup") return "volup";
      if (k === "volumedown") return "voldown";
      if (k === "mute") return "mute";
      if (k === "super+l") return "lock";
      if (k === "super+d") return "desktop";
      if (k === "ctrl+alt+left") return "wsleft";
      if (k === "ctrl+alt+right") return "wsright";
    }
    return "default";
  };

  return (
    <div className={dark ? "dark" : ""}>
      <div className="h-screen overflow-hidden bg-[#F5F5F7] text-[#1D1D1F] dark:bg-[#161618] dark:text-[#F5F5F7] transition-colors duration-200 flex">
        {/* Fixed Sidebar */}
        <aside className="w-64 h-full shrink-0 border-e border-black/[0.07] dark:border-white/[0.08] bg-white/75 dark:bg-[#1E1E20]/80 backdrop-blur-2xl flex flex-col justify-between p-3.5 select-none">
          <div className="space-y-4">
            <div className="px-2 pt-1 flex items-center justify-between gap-2">
              <span className="text-[15px] font-semibold tracking-tight">{t.appName}</span>
              <div className="flex items-center gap-1">
                <button
                  onClick={() => setLang((l) => (l === "en" ? "ar" : "en"))}
                  className="px-2 py-1 rounded-lg text-[11px] font-semibold text-[#007AFF] dark:text-[#0A84FF] bg-[#007AFF]/10 hover:bg-[#007AFF]/15 transition cursor-pointer"
                >
                  {lang === "en" ? "عربي" : "EN"}
                </button>
                <button
                  onClick={() => setDark((d) => !d)}
                  aria-label="Toggle appearance"
                  className="p-1.5 rounded-lg text-[#6E6E73] dark:text-[#98989D] hover:bg-black/[0.05] dark:hover:bg-white/[0.08] transition cursor-pointer"
                >
                  {dark ? <Sun className="w-4 h-4" /> : <Moon className="w-4 h-4" />}
                </button>
              </div>
            </div>

            <div>
              <div className="px-2.5 pb-1.5 text-[11px] font-semibold text-[#86868B] uppercase tracking-wide">
                {t.devices}
              </div>

              {loading ? (
                <div className="space-y-1.5 px-1">
                  {[1, 2].map((i) => (
                    <div key={i} className="h-12 rounded-xl bg-black/[0.05] dark:bg-white/[0.06] animate-pulse" />
                  ))}
                </div>
              ) : data?.devices.length === 0 ? (
                <div className="px-2.5 py-3 text-[12px] text-[#86868B] leading-relaxed">
                  {t.noDevices}
                </div>
              ) : (
                <div className="space-y-1">
                  {data?.devices.map((dev) => {
                    const active = selectedDevice?.id === dev.id;
                    const isKb = dev.kind.toLowerCase().includes("keyboard");
                    return (
                      <button
                        key={dev.id}
                        onClick={() => setSelectedId(dev.id)}
                        className={`w-full text-start px-2.5 py-2 rounded-[10px] flex items-center justify-between gap-2 transition cursor-pointer ${
                          active
                            ? "bg-[#007AFF] dark:bg-[#0A84FF] text-white shadow-sm"
                            : "hover:bg-black/[0.05] dark:hover:bg-white/[0.06] text-[#1D1D1F] dark:text-[#F5F5F7]"
                        }`}
                      >
                        <div className="flex items-center gap-2.5 min-w-0">
                          <div
                            className={`w-7 h-7 rounded-lg flex items-center justify-center shrink-0 ${
                              active
                                ? "bg-white/20 text-white"
                                : "bg-black/[0.05] dark:bg-white/[0.08] text-[#6E6E73] dark:text-[#98989D]"
                            }`}
                          >
                            {isKb ? <Keyboard className="w-4 h-4" /> : <Mouse className="w-4 h-4" />}
                          </div>
                          <div className="min-w-0">
                            <div className="text-[13px] font-medium truncate">{dev.name}</div>
                            <div
                              className={`text-[11px] truncate ${
                                active ? "text-white/80" : "text-[#86868B]"
                              }`}
                            >
                              {dev.has_battery
                                ? dev.battery_percent >= 0
                                  ? `${dev.battery_percent}% • ${translateBus(dev.bus)}`
                                  : `${translateLevel(dev.battery_level)} • ${translateBus(dev.bus)}`
                                : translateBus(dev.bus)}
                            </div>
                          </div>
                        </div>
                      </button>
                    );
                  })}
                </div>
              )}
            </div>
          </div>

          <div className="px-2 pt-3 border-t border-black/[0.06] dark:border-white/[0.07] flex items-center justify-between text-[11px] text-[#86868B]">
            <span className="flex items-center gap-1.5">
              <span
                className={`w-2 h-2 rounded-full ${
                  data?.daemon_connected ? "bg-[#34C759] animate-pulse" : "bg-[#007AFF] animate-pulse"
                }`}
              />
              {data?.daemon_connected ? t.daemonActive : t.liveSync}
            </span>
            <button
              onClick={() => void load("manual")}
              disabled={refreshing}
              className="flex items-center gap-1 text-[#007AFF] dark:text-[#0A84FF] font-medium hover:opacity-80 transition cursor-pointer disabled:opacity-40"
            >
              <RefreshCw className={`w-3 h-3 ${refreshing ? "animate-spin" : ""}`} />
              {t.refresh}
            </button>
          </div>
        </aside>

        {/* Scrollable Main Content */}
        <main className="flex-1 min-w-0 h-full overflow-y-auto">
          <div className="max-w-3xl mx-auto px-7 py-6 space-y-6">
            {data && data.conflicts.length > 0 && (
              <div className="px-4 py-3 rounded-xl bg-[#FF9500]/10 border border-[#FF9500]/25 flex items-center gap-3 text-[12.5px] text-[#9A5B00] dark:text-[#FFD60A]">
                <AlertTriangle className="w-4 h-4 shrink-0 text-[#FF9500]" />
                <span>
                  <strong>{data.conflicts.map((c) => c.name).join(", ")}</strong> {t.conflictSuffix}
                </span>
              </div>
            )}

            {error && (
              <div className="px-4 py-3.5 rounded-2xl bg-[#FF3B30]/10 border border-[#FF3B30]/25 flex items-start justify-between gap-4">
                <div className="space-y-1 min-w-0">
                  <div className="flex items-center gap-2">
                    <span className="text-[13px] font-semibold text-[#FF3B30] dark:text-[#FF453A]">
                      {t.errorTitle}
                    </span>
                    <span
                      dir="ltr"
                      className="text-[10.5px] font-mono font-semibold px-2 py-0.5 rounded-md bg-[#FF3B30]/15 text-[#FF3B30] dark:text-[#FF453A]"
                    >
                      {error.code}
                    </span>
                  </div>
                  <p className="text-[12.5px] text-[#1D1D1F]/80 dark:text-[#F5F5F7]/80">
                    {error.message}
                  </p>
                </div>

                <div className="flex items-center gap-1.5 shrink-0">
                  <button
                    type="button"
                    onClick={() => {
                      void navigator.clipboard.writeText(`[${error.code}] ${error.raw}`);
                      setCopiedError(true);
                      window.setTimeout(() => setCopiedError(false), 1800);
                    }}
                    className="inline-flex items-center gap-1 text-[11.5px] font-medium px-2.5 py-1 rounded-lg bg-white/80 dark:bg-white/10 hover:bg-white dark:hover:bg-white/15 border border-black/[0.08] dark:border-white/[0.1] transition cursor-pointer"
                  >
                    {copiedError ? (
                      <>
                        <Check className="w-3 h-3 text-[#34C759]" /> {t.copiedError}
                      </>
                    ) : (
                      <>
                        <Copy className="w-3 h-3" /> {t.copyError}
                      </>
                    )}
                  </button>
                  <button
                    type="button"
                    onClick={() => setError(null)}
                    aria-label="Dismiss error"
                    className="p-1 rounded-lg text-[#86868B] hover:bg-black/[0.06] dark:hover:bg-white/[0.08] transition cursor-pointer"
                  >
                    <X className="w-3.5 h-3.5" />
                  </button>
                </div>
              </div>
            )}

            {selectedDevice ? (
              <>
                {/* Top Segmented Bar + Undo + Toast */}
                <div className="flex items-center justify-between gap-3">
                  <div className="inline-flex p-0.5 rounded-[9px] bg-black/[0.06] dark:bg-white/[0.08]">
                    <button
                      onClick={() => setTab("settings")}
                      className={`px-3.5 py-1 rounded-[7px] text-[12.5px] font-medium transition cursor-pointer ${
                        tab === "settings"
                          ? "bg-white dark:bg-[#3A3A3C] text-[#1D1D1F] dark:text-white shadow-sm"
                          : "text-[#6E6E73] dark:text-[#98989D]"
                      }`}
                    >
                      {t.overview}
                    </button>
                    <button
                      onClick={() => setTab("buttons")}
                      className={`px-3.5 py-1 rounded-[7px] text-[12.5px] font-medium transition cursor-pointer ${
                        tab === "buttons"
                          ? "bg-white dark:bg-[#3A3A3C] text-[#1D1D1F] dark:text-white shadow-sm"
                          : "text-[#6E6E73] dark:text-[#98989D]"
                      }`}
                    >
                      {t.buttonsTab}
                    </button>
                    <button
                      onClick={() => setTab("diagnostics")}
                      className={`px-3.5 py-1 rounded-[7px] text-[12.5px] font-medium transition cursor-pointer ${
                        tab === "diagnostics"
                          ? "bg-white dark:bg-[#3A3A3C] text-[#1D1D1F] dark:text-white shadow-sm"
                          : "text-[#6E6E73] dark:text-[#98989D]"
                      }`}
                    >
                      {t.diagnostics}
                    </button>
                  </div>

                  <div className="flex items-center gap-2">
                    {toast && (
                      <span className="inline-flex items-center gap-1 text-[12px] font-medium text-[#34C759] dark:text-[#30D158]">
                        <Check className="w-3.5 h-3.5" /> {toast}
                      </span>
                    )}
                    {undoFn && (
                      <button
                        onClick={() => void undoFn().then(() => setUndoFn(null))}
                        disabled={saving}
                        className="inline-flex items-center gap-1 text-[12px] font-medium px-2.5 py-1 rounded-lg bg-black/[0.06] dark:bg-white/[0.08] hover:bg-black/[0.1] dark:hover:bg-white/[0.14] transition cursor-pointer"
                      >
                        <RotateCcw className="w-3 h-3" /> {t.undo}
                      </button>
                    )}
                    <button
                      type="button"
                      disabled={saving}
                      onClick={() => {
                        void invoke<string>("backup_device_config", {
                          deviceId: selectedDevice.id,
                        })
                          .then(() => showToast(t.backupSavedToast))
                          .catch((err) =>
                            setError(formatUserError(err instanceof Error ? err.message : String(err)))
                          );
                      }}
                      className="text-[11.5px] font-medium px-2.5 py-1 rounded-lg bg-black/[0.05] dark:bg-white/[0.07] hover:bg-black/[0.09] dark:hover:bg-white/[0.12] transition cursor-pointer disabled:opacity-50"
                    >
                      {t.backupBtn}
                    </button>
                    <button
                      type="button"
                      disabled={saving}
                      onClick={() => {
                        void invoke("restore_device_backup", {
                          deviceId: selectedDevice.id,
                          deviceName: selectedDevice.name,
                        })
                          .then(async () => {
                            await loadDeviceDetails(selectedDevice);
                            showToast(t.restoredToast);
                          })
                          .catch((err) =>
                            setError(formatUserError(err instanceof Error ? err.message : String(err)))
                          );
                      }}
                      className="text-[11.5px] font-medium px-2.5 py-1 rounded-lg text-[#FF3B30] dark:text-[#FF453A] bg-[#FF3B30]/10 hover:bg-[#FF3B30]/15 transition cursor-pointer disabled:opacity-50"
                    >
                      {t.restoreBtn}
                    </button>
                  </div>
                </div>

                {tab === "settings" && (
                  <div className="space-y-6 pb-8">
                    {/* Hero Device Card */}
                    <section className="rounded-2xl bg-white dark:bg-[#242426] border border-black/[0.06] dark:border-white/[0.08] p-6 shadow-[0_1px_3px_rgba(0,0,0,0.04)]">
                      <div className="flex flex-col sm:flex-row items-center gap-6">
                        <div className="w-56 shrink-0">
                          <DeviceIllustration
                            kind={selectedDevice.kind}
                            name={selectedDevice.name}
                            hasSolar={hasSolar}
                            isCritical={batAccent.critical}
                          />
                        </div>

                        <div className="flex-1 min-w-0 space-y-3 text-center sm:text-start">
                          <div>
                            <h1 className="text-[22px] font-semibold tracking-tight">
                              {selectedDevice.name}
                            </h1>
                            <div className="mt-1 flex flex-wrap items-center justify-center sm:justify-start gap-2 text-[12.5px] text-[#6E6E73] dark:text-[#98989D]">
                              <span className="inline-flex items-center gap-1">
                                {selectedDevice.bus === "Bluetooth" ? (
                                  <Bluetooth className="w-3.5 h-3.5 text-[#007AFF] dark:text-[#0A84FF]" />
                                ) : (
                                  <Usb className="w-3.5 h-3.5 text-[#34C759]" />
                                )}
                                {translateBus(selectedDevice.bus)}
                              </span>
                              <span>•</span>
                              <span>{translateKind(selectedDevice.kind)}</span>
                              {hasSolar && (
                                <>
                                  <span>•</span>
                                  <span className="inline-flex items-center gap-1 text-[#FF9500] dark:text-[#FF9F0A] font-medium">
                                    <Zap className="w-3.5 h-3.5" /> {t.solar}
                                    {settings?.solar ? ` (${t.solarLight}: ${settings.solar.light_level})` : ""}
                                  </span>
                                </>
                              )}
                            </div>
                          </div>

                          {selectedDevice.has_battery && (
                            <div className="pt-1 space-y-2">
                              <div className="flex items-center justify-between text-[13px]">
                                <span className="inline-flex items-center gap-1.5 font-medium">
                                  <BatteryGlyph
                                    percent={selectedDevice.battery_percent}
                                    charging={selectedDevice.charging_status}
                                  />
                                  {t.battery}
                                  {selectedDevice.battery_level
                                    ? ` — ${translateLevel(selectedDevice.battery_level)}`
                                    : ""}
                                </span>
                                <span className={`font-semibold ${batAccent.text}`}>
                                  {selectedDevice.battery_percent >= 0
                                    ? `${selectedDevice.battery_percent}%`
                                    : translateLevel(selectedDevice.battery_level)}
                                </span>
                              </div>
                              <div className="h-2 w-full rounded-full bg-black/[0.06] dark:bg-white/[0.1] overflow-hidden flex justify-start">
                                <div
                                  className={`h-full rounded-full ${batAccent.bar} transition-all duration-500`}
                                  style={{
                                    width: `${Math.max(
                                      4,
                                      Math.min(
                                        100,
                                        selectedDevice.battery_percent >= 0
                                          ? selectedDevice.battery_percent
                                          : 50
                                      )
                                    )}%`,
                                  }}
                                />
                              </div>
                              <div className="text-[11.5px] text-[#86868B]">
                                {t.status}: {translateCharging(selectedDevice.charging_status)}
                              </div>
                            </div>
                          )}
                        </div>
                      </div>
                    </section>

                    {/* Pointer & Scroll Settings (Mouse) */}
                    {(settings?.dpi || settings?.smart_shift || settings?.hires_wheel || settings?.thumb_wheel) && (
                      <section className="space-y-2">
                        <h2 className="px-1 text-[12px] font-semibold uppercase tracking-wide text-[#86868B]">
                          {t.pointerSection}
                        </h2>
                        <div className="rounded-2xl bg-white dark:bg-[#242426] border border-black/[0.06] dark:border-white/[0.08] divide-y divide-black/[0.06] dark:divide-white/[0.07]">
                          {settings.dpi && (
                            <div className="px-4 py-3.5 space-y-2">
                              <div className="flex items-center justify-between">
                                <div>
                                  <div className="text-[13.5px] font-medium">{t.dpiTitle}</div>
                                  <div className="text-[12px] text-[#86868B]">{t.dpiSubtitle}</div>
                                </div>
                                <span className="text-[13px] font-semibold text-[#007AFF] dark:text-[#0A84FF]" dir="ltr">
                                  {settings.dpi.current} DPI
                                </span>
                              </div>
                              <input
                                type="range"
                                min={settings.dpi.min}
                                max={settings.dpi.max}
                                step={settings.dpi.step}
                                value={settings.dpi.current}
                                onChange={(e) => {
                                  const next = Number(e.target.value);
                                  const prev = settings.dpi!.current;
                                  setSettings((s) =>
                                    s && s.dpi ? { ...s, dpi: { ...s.dpi, current: next } } : s
                                  );
                                  void runWrite(
                                    () =>
                                      invoke("set_dpi", {
                                        deviceId: selectedDevice.id,
                                        dpi: next,
                                      }),
                                    () =>
                                      invoke("set_dpi", {
                                        deviceId: selectedDevice.id,
                                        dpi: prev,
                                      })
                                  );
                                }}
                                className="w-full accent-[#007AFF] cursor-pointer"
                              />
                            </div>
                          )}

                          {settings.smart_shift && (
                            <div className="px-4 py-3.5 flex items-center justify-between gap-4">
                              <div>
                                <div className="text-[13.5px] font-medium">{t.smartShiftTitle}</div>
                                <div className="text-[12px] text-[#86868B]">{t.smartShiftSubtitle}</div>
                              </div>
                              <div className="inline-flex p-0.5 rounded-lg bg-black/[0.06] dark:bg-white/[0.08]">
                                <button
                                  onClick={() => {
                                    const prev = settings.smart_shift!;
                                    void runWrite(
                                      () =>
                                        invoke("set_smart_shift", {
                                          deviceId: selectedDevice.id,
                                          ratchet: true,
                                          threshold: prev.auto_disengage,
                                        }),
                                      () =>
                                        invoke("set_smart_shift", {
                                          deviceId: selectedDevice.id,
                                          ratchet: prev.ratchet_mode,
                                          threshold: prev.auto_disengage,
                                        })
                                    );
                                  }}
                                  className={`px-3 py-1 rounded-md text-[12px] font-medium cursor-pointer ${
                                    settings.smart_shift.ratchet_mode
                                      ? "bg-white dark:bg-[#3A3A3C] shadow-sm"
                                      : "text-[#86868B]"
                                  }`}
                                >
                                  {t.ratchet}
                                </button>
                                <button
                                  onClick={() => {
                                    const prev = settings.smart_shift!;
                                    void runWrite(
                                      () =>
                                        invoke("set_smart_shift", {
                                          deviceId: selectedDevice.id,
                                          ratchet: false,
                                          threshold: prev.auto_disengage,
                                        }),
                                      () =>
                                        invoke("set_smart_shift", {
                                          deviceId: selectedDevice.id,
                                          ratchet: prev.ratchet_mode,
                                          threshold: prev.auto_disengage,
                                        })
                                    );
                                  }}
                                  className={`px-3 py-1 rounded-md text-[12px] font-medium cursor-pointer ${
                                    !settings.smart_shift.ratchet_mode
                                      ? "bg-white dark:bg-[#3A3A3C] shadow-sm"
                                      : "text-[#86868B]"
                                  }`}
                                >
                                  {t.freeSpin}
                                </button>
                              </div>
                            </div>
                          )}

                          {settings.hires_wheel && (
                            <>
                              <div className="px-4 py-3.5 flex items-center justify-between gap-4">
                                <div>
                                  <div className="text-[13.5px] font-medium">{t.hiresTitle}</div>
                                  <div className="text-[12px] text-[#86868B]">{t.hiresSubtitle}</div>
                                </div>
                                <AppleToggle
                                  checked={settings.hires_wheel.hires}
                                  disabled={saving}
                                  onChange={(next) => {
                                    const prev = settings.hires_wheel!;
                                    void runWrite(
                                      () =>
                                        invoke("set_hires_wheel", {
                                          deviceId: selectedDevice.id,
                                          hires: next,
                                          invert: prev.invert,
                                        }),
                                      () =>
                                        invoke("set_hires_wheel", {
                                          deviceId: selectedDevice.id,
                                          hires: prev.hires,
                                          invert: prev.invert,
                                        })
                                    );
                                  }}
                                />
                              </div>
                              <div className="px-4 py-3.5 flex items-center justify-between gap-4">
                                <div>
                                  <div className="text-[13.5px] font-medium">{t.invertScrollTitle}</div>
                                  <div className="text-[12px] text-[#86868B]">{t.invertScrollSubtitle}</div>
                                </div>
                                <AppleToggle
                                  checked={settings.hires_wheel.invert}
                                  disabled={saving}
                                  onChange={(next) => {
                                    const prev = settings.hires_wheel!;
                                    void runWrite(
                                      () =>
                                        invoke("set_hires_wheel", {
                                          deviceId: selectedDevice.id,
                                          hires: prev.hires,
                                          invert: next,
                                        }),
                                      () =>
                                        invoke("set_hires_wheel", {
                                          deviceId: selectedDevice.id,
                                          hires: prev.hires,
                                          invert: prev.invert,
                                        })
                                    );
                                  }}
                                />
                              </div>
                            </>
                          )}

                          {settings.thumb_wheel && (
                            <div className="px-4 py-3.5 flex items-center justify-between gap-4">
                              <div>
                                <div className="text-[13.5px] font-medium">{t.thumbWheelTitle}</div>
                                <div className="text-[12px] text-[#86868B]">{t.thumbWheelSubtitle}</div>
                              </div>
                              <AppleToggle
                                checked={settings.thumb_wheel.invert}
                                disabled={saving}
                                onChange={(next) => {
                                  const prev = settings.thumb_wheel!;
                                  void runWrite(
                                    () =>
                                      invoke("set_thumb_wheel", {
                                        deviceId: selectedDevice.id,
                                        divert: prev.divert,
                                        invert: next,
                                      }),
                                    () =>
                                      invoke("set_thumb_wheel", {
                                        deviceId: selectedDevice.id,
                                        divert: prev.divert,
                                        invert: prev.invert,
                                      })
                                  );
                                }}
                              />
                            </div>
                          )}
                        </div>
                      </section>
                    )}

                    {/* Keyboard & Connectivity Settings */}
                    {(settings?.fn_inverted !== null ||
                      settings?.os_platform !== null ||
                      settings?.host_info) && (
                      <section className="space-y-2">
                        <h2 className="px-1 text-[12px] font-semibold uppercase tracking-wide text-[#86868B]">
                          {t.keyboardSection}
                        </h2>
                        <div className="rounded-2xl bg-white dark:bg-[#242426] border border-black/[0.06] dark:border-white/[0.08] divide-y divide-black/[0.06] dark:divide-white/[0.07]">
                          {settings?.fn_inverted !== null && settings?.fn_inverted !== undefined && (
                            <div className="px-4 py-3.5 flex items-center justify-between gap-4">
                              <div>
                                <div className="text-[13.5px] font-medium">{t.fnInvTitle}</div>
                                <div className="text-[12px] text-[#86868B]">{t.fnInvSubtitle}</div>
                              </div>
                              <AppleToggle
                                checked={settings.fn_inverted}
                                disabled={saving}
                                onChange={(next) => {
                                  const prev = settings.fn_inverted!;
                                  void runWrite(
                                    () =>
                                      invoke("set_fn_inversion", {
                                        deviceId: selectedDevice.id,
                                        inverted: next,
                                      }),
                                    () =>
                                      invoke("set_fn_inversion", {
                                        deviceId: selectedDevice.id,
                                        inverted: prev,
                                      })
                                  );
                                }}
                              />
                            </div>
                          )}

                          {settings?.os_platform !== null && settings?.os_platform !== undefined && (
                            <div className="px-4 py-3.5 flex items-center justify-between gap-4">
                              <div>
                                <div className="text-[13.5px] font-medium">{t.osLayoutTitle}</div>
                                <div className="text-[12px] text-[#86868B]">{t.osLayoutSubtitle}</div>
                              </div>
                              <div className="inline-flex p-0.5 rounded-lg bg-black/[0.06] dark:bg-white/[0.08]">
                                {[
                                  { idx: 0, label: "Linux / Win" },
                                  { idx: 1, label: "macOS" },
                                ].map((os) => (
                                  <button
                                    key={os.idx}
                                    onClick={() => {
                                      const prev = settings.os_platform!;
                                      void runWrite(
                                        () =>
                                          invoke("set_os_platform", {
                                            deviceId: selectedDevice.id,
                                            platformIdx: os.idx,
                                          }),
                                        () =>
                                          invoke("set_os_platform", {
                                            deviceId: selectedDevice.id,
                                            platformIdx: prev,
                                          })
                                      );
                                    }}
                                    className={`px-3 py-1 rounded-md text-[12px] font-medium cursor-pointer ${
                                      settings.os_platform === os.idx
                                        ? "bg-white dark:bg-[#3A3A3C] shadow-sm"
                                        : "text-[#86868B]"
                                    }`}
                                  >
                                    {os.label}
                                  </button>
                                ))}
                              </div>
                            </div>
                          )}

                          {settings?.host_info && (
                            <div className="px-4 py-3.5 flex items-center justify-between gap-4">
                              <div>
                                <div className="text-[13.5px] font-medium">{t.easySwitchTitle}</div>
                                <div className="text-[12px] text-[#86868B]">{t.easySwitchSubtitle}</div>
                              </div>
                              <div className="inline-flex p-0.5 rounded-lg bg-black/[0.06] dark:bg-white/[0.08]">
                                {Array.from({ length: settings.host_info.num_hosts }).map((_, idx) => (
                                  <button
                                    key={idx}
                                    onClick={() =>
                                      void runWrite(() =>
                                        invoke("set_current_host", {
                                          deviceId: selectedDevice.id,
                                          hostIdx: idx,
                                        })
                                      )
                                    }
                                    className={`px-3 py-1 rounded-md text-[12px] font-medium cursor-pointer ${
                                      settings.host_info?.current_host === idx
                                        ? "bg-[#007AFF] text-white shadow-sm"
                                        : "text-[#86868B]"
                                    }`}
                                  >
                                    {t.channel} {idx + 1}
                                  </button>
                                ))}
                              </div>
                            </div>
                          )}
                        </div>
                      </section>
                    )}
                  </div>
                )}

                {tab === "buttons" && (
                  <div className="space-y-6 pb-8">
                    {/* Button & Key Remapping */}
                    <section className="space-y-2">
                      <div>
                        <h2 className="px-1 text-[12px] font-semibold uppercase tracking-wide text-[#86868B]">
                          {t.buttonsTitle}
                        </h2>
                        <p className="px-1 text-[12px] text-[#86868B]">{t.buttonsSubtitle}</p>
                      </div>
                      <div className="rounded-2xl bg-white dark:bg-[#242426] border border-black/[0.08] dark:border-white/[0.1] divide-y divide-black/[0.06] dark:divide-white/[0.08]">
                        {controlsLoading ? (
                          <div className="p-4 space-y-2.5">
                            {[1, 2, 3].map((i) => (
                              <div key={i} className="h-9 rounded-lg bg-black/[0.05] dark:bg-white/[0.06] animate-pulse" />
                            ))}
                          </div>
                        ) : controls.filter((c) => (c.flags & 0x20) !== 0).length === 0 ? (
                          <div className="p-4 text-[13px] text-[#86868B]">{t.noControls}</div>
                        ) : (
                          controls
                            .filter((c) => (c.flags & 0x20) !== 0)
                            .map((ctrl) => {
                            const savedAction = profile?.default_settings.remaps[ctrl.cid];
                            const currentVal =
                              customCmdCid === ctrl.cid ? "custom" : actionKey(savedAction);
                            return (
                              <div key={ctrl.cid} className="px-4 py-3 space-y-2.5">
                                <div className="flex items-center justify-between gap-4">
                                  <div className="min-w-0">
                                    <div className="text-[13.5px] font-medium truncate">
                                      {getControlName(ctrl.cid, ctrl.index, t.controlLabel)}
                                    </div>
                                    {savedAction?.type === "command" && savedAction.cmd && (
                                      <div className="text-[11px] text-[#86868B] truncate" dir="ltr">
                                        {savedAction.cmd}
                                      </div>
                                    )}
                                  </div>
                                  <ActionMenu
                                    value={currentVal}
                                    disabled={saving}
                                    options={PRESET_ACTIONS.map((p) => ({
                                      label: p.label,
                                      value: p.value,
                                    }))}
                                    onSelect={(val) => {
                                      if (val === "custom") {
                                        setCustomCmdCid(ctrl.cid);
                                        setCustomCmdText(
                                          savedAction?.type === "command" ? savedAction.cmd : ""
                                        );
                                        return;
                                      }
                                      setCustomCmdCid(null);
                                      const chosen = PRESET_ACTIONS.find((p) => p.value === val);
                                      if (!chosen) return;
                                      void runWrite(() =>
                                        invoke("set_control_remap", {
                                          deviceId: selectedDevice.id,
                                          cid: ctrl.cid,
                                          action: chosen.action,
                                        })
                                      );
                                    }}
                                  />
                                </div>

                                {customCmdCid === ctrl.cid && (
                                  <div className="flex gap-2 pt-1">
                                    <input
                                      type="text"
                                      dir="ltr"
                                      value={customCmdText}
                                      onChange={(e) => setCustomCmdText(e.target.value)}
                                      placeholder={t.customCmdPlaceholder}
                                      className="flex-1 text-[12.5px] px-3 py-1.5 rounded-lg bg-black/[0.04] dark:bg-white/[0.06] border border-black/[0.1] dark:border-white/[0.12] outline-none"
                                    />
                                    <button
                                      type="button"
                                      onClick={() => {
                                        const cmd = customCmdText.trim();
                                        if (!cmd) return;
                                        setCustomCmdCid(null);
                                        void runWrite(() =>
                                          invoke("set_control_remap", {
                                            deviceId: selectedDevice.id,
                                            cid: ctrl.cid,
                                            action: { type: "command", cmd },
                                          })
                                        );
                                      }}
                                      className="px-3 py-1.5 rounded-lg bg-[#007AFF] text-white text-[12px] font-medium cursor-pointer"
                                    >
                                      {t.saveCmd}
                                    </button>
                                  </div>
                                )}
                              </div>
                            );
                          })
                        )}
                      </div>
                    </section>

                    {/* 4-Way Gesture Button (when mouse has Gesture Button CID 195) */}
                    {controls.some((c) => c.cid === 195) && (
                      <section className="space-y-2">
                        <div>
                          <h2 className="px-1 text-[12px] font-semibold uppercase tracking-wide text-[#86868B]">
                            {t.gesturesTitle}
                          </h2>
                          <p className="px-1 text-[12px] text-[#86868B]">{t.gesturesSubtitle}</p>
                        </div>
                        <div className="rounded-2xl bg-white dark:bg-[#242426] border border-black/[0.08] dark:border-white/[0.1] divide-y divide-black/[0.06] dark:divide-white/[0.08]">
                          {(
                            [
                              { key: "tap", label: t.gestureTap },
                              { key: "up", label: t.gestureUp },
                              { key: "down", label: t.gestureDown },
                              { key: "left", label: t.gestureLeft },
                              { key: "right", label: t.gestureRight },
                            ] as { key: keyof GestureMappings; label: string }[]
                          ).map((dir) => {
                            const currentVal = actionKey(
                              profile?.default_settings.gestures?.[dir.key] ?? undefined
                            );
                            return (
                              <div
                                key={dir.key}
                                className="px-4 py-3 flex items-center justify-between gap-4"
                              >
                                <div className="text-[13.5px] font-medium">{dir.label}</div>
                                <ActionMenu
                                  value={currentVal}
                                  disabled={saving}
                                  options={PRESET_ACTIONS.map((p) => ({
                                    label: p.label,
                                    value: p.value,
                                  }))}
                                  onSelect={(val) => {
                                    const chosen = PRESET_ACTIONS.find((p) => p.value === val);
                                    if (!chosen) return;
                                    const nextGestures: GestureMappings = {
                                      ...(profile?.default_settings.gestures ?? {}),
                                      [dir.key]:
                                        chosen.action.type === "default" ? null : chosen.action,
                                    };
                                    void runWrite(() =>
                                      invoke("set_gesture_mappings", {
                                        deviceId: selectedDevice.id,
                                        gestures: nextGestures,
                                      })
                                    );
                                  }}
                                />
                              </div>
                            );
                          })}
                        </div>
                      </section>
                    )}

                    {/* Per-App Profiles */}
                    <section className="space-y-2">
                      <div>
                        <h2 className="px-1 text-[12px] font-semibold uppercase tracking-wide text-[#86868B]">
                          {t.appProfilesTitle}
                        </h2>
                        <p className="px-1 text-[12px] text-[#86868B]">{t.appProfilesSubtitle}</p>
                      </div>
                      <div className="rounded-2xl bg-white dark:bg-[#242426] border border-black/[0.06] dark:border-white/[0.08] p-4 space-y-3">
                        <div className="flex gap-2">
                          <input
                            type="text"
                            value={newAppMatch}
                            onChange={(e) => setNewAppMatch(e.target.value)}
                            placeholder={t.appMatchPlaceholder}
                            className="flex-1 text-[13px] px-3 py-1.5 rounded-lg bg-black/[0.04] dark:bg-white/[0.06] border border-black/[0.08] dark:border-white/[0.1] outline-none"
                          />
                          <button
                            onClick={() => {
                              const trimmed = newAppMatch.trim();
                              if (!trimmed) return;
                              void runWrite(async () => {
                                await invoke("add_app_rule", {
                                  deviceName: selectedDevice.name,
                                  appMatch: trimmed,
                                  dpi: settings?.dpi?.current ?? null,
                                  fnInverted: settings?.fn_inverted ?? null,
                                });
                                setNewAppMatch("");
                              });
                            }}
                            className="inline-flex items-center gap-1 px-3.5 py-1.5 rounded-lg bg-[#007AFF] text-white text-[12.5px] font-medium hover:opacity-90 transition cursor-pointer"
                          >
                            <Plus className="w-3.5 h-3.5" /> {t.addRule}
                          </button>
                        </div>

                        {profile?.app_rules.map((rule) => (
                          <div
                            key={rule.app_match}
                            className="px-3 py-2 rounded-xl bg-black/[0.03] dark:bg-white/[0.04] flex items-center justify-between gap-3 text-[12.5px]"
                          >
                            <span className="font-medium truncate">{rule.app_match}</span>
                            <div className="flex items-center gap-2 shrink-0">
                              <span className="text-[#86868B]" dir="ltr">
                                {rule.settings.dpi ? `${rule.settings.dpi} DPI` : ""}{" "}
                                {rule.settings.fn_inverted !== undefined && rule.settings.fn_inverted !== null
                                  ? `Fn: ${rule.settings.fn_inverted ? "F1-F12" : "Media"}`
                                  : ""}
                              </span>
                              <button
                                type="button"
                                aria-label="Delete rule"
                                disabled={saving}
                                onClick={() =>
                                  void runWrite(() =>
                                    invoke("remove_app_rule", {
                                      deviceName: selectedDevice.name,
                                      appMatch: rule.app_match,
                                    })
                                  )
                                }
                                className="p-1 rounded-md text-[#86868B] hover:text-[#FF3B30] hover:bg-[#FF3B30]/10 transition cursor-pointer disabled:opacity-50"
                              >
                                <Trash2 className="w-3.5 h-3.5" />
                              </button>
                            </div>
                          </div>
                        ))}
                      </div>
                    </section>
                  </div>
                )}

                {tab === "diagnostics" && (
                  <section className="rounded-2xl bg-white dark:bg-[#242426] border border-black/[0.08] dark:border-white/[0.1] overflow-hidden mb-6">
                    <div className="px-4 py-3 border-b border-black/[0.07] dark:border-white/[0.08] flex items-center justify-between text-[12px] text-[#86868B]">
                      <span dir="ltr">
                        HID++ {selectedDevice.protocol} • {selectedDevice.path}
                      </span>
                      <span>
                        {selectedDevice.features.length} {t.featuresReported}
                      </span>
                    </div>
                    <table className="w-full table-fixed text-start text-[12.5px] border-collapse">
                      <thead className="bg-black/[0.03] dark:bg-white/[0.04] text-[#86868B] text-[11px] uppercase border-b border-black/[0.06] dark:border-white/[0.08]">
                        <tr>
                          <th className="w-20 py-2.5 px-4 font-semibold text-start">{t.colIndex}</th>
                          <th className="py-2.5 px-4 font-semibold text-start">{t.colFeature}</th>
                          <th className="w-24 py-2.5 px-4 font-semibold text-start">{t.colVersion}</th>
                          <th className="w-36 py-2.5 px-4 font-semibold text-start">{t.colVisibility}</th>
                        </tr>
                      </thead>
                      <tbody className="divide-y divide-black/[0.05] dark:divide-white/[0.06]">
                        {selectedDevice.features.map((f) => (
                          <tr key={f.index} className="hover:bg-black/[0.02] dark:hover:bg-white/[0.02]">
                            <td className="py-2.5 px-4 font-mono tabular-nums text-[#86868B]">
                              #{f.index}
                            </td>
                            <td className="py-2.5 px-4 font-medium truncate">{f.name}</td>
                            <td className="py-2.5 px-4 tabular-nums">
                              v{f.version}
                            </td>
                            <td className="py-2.5 px-4 text-[#86868B] truncate">
                              {[
                                f.hidden && "hidden",
                                f.obsolete && "obsolete",
                                f.engineering && "engineering",
                              ]
                                .filter(Boolean)
                                .join(", ") || t.visibilityPublic}
                            </td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </section>
                )}
              </>
            ) : (
              <div className="h-80 flex items-center justify-center text-[13.5px] text-[#86868B]">
                {t.selectDevice}
              </div>
            )}
          </div>
        </main>
      </div>
    </div>
  );
}
