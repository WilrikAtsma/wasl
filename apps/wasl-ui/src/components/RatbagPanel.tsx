import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Activity, Gauge, Lightbulb } from "lucide-react";
import type { TRANSLATIONS } from "../i18n";
import type { RatbagChange, RatbagLed, RatbagSettings } from "../types";
import { Section, Segmented, SettingRow } from "./ui";

type Texts = (typeof TRANSLATIONS)["en" | "ar"];

/** "1000 Hz" stays in this order in Arabic too. */
const ltr = (text: string) => `\u2066${text}\u2069`;

const selectClass =
  "px-2.5 py-1.5 rounded-lg bg-black/[0.05] dark:bg-white/[0.08] text-[12.5px] text-[#1D1D1F] dark:text-[#F5F5F7] cursor-pointer disabled:opacity-50";

/** Few options as buttons, many as a list. */
function Choice({
  value,
  options,
  disabled,
  onChange,
}: {
  value: number;
  options: { value: number; label: string }[];
  disabled: boolean;
  onChange: (next: number) => void;
}) {
  if (options.length <= 4) {
    return <Segmented value={value} options={options} disabled={disabled} onChange={onChange} />;
  }
  return (
    <select value={value} disabled={disabled} onChange={(e) => onChange(Number(e.target.value))} className={selectClass}>
      {options.map((o) => (
        <option key={o.value} value={o.value}>
          {o.label}
        </option>
      ))}
    </select>
  );
}

/** A colour depth of 2 has 1 bit per colour: 0 or 1. */
const toHex = (color: RatbagLed["color"], depth: number) =>
  "#" + color.map((c) => (depth === 2 ? c * 255 : c).toString(16).padStart(2, "0")).join("");
const fromHex = (hex: string, depth: number): RatbagLed["color"] => {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
  return [r, g, b].map((c) => (depth === 2 ? Number(c >= 128) : c)) as RatbagLed["color"];
};

function LightRow({
  led,
  title,
  saving,
  t,
  onChange,
}: {
  led: RatbagLed;
  title: string;
  saving: boolean;
  t: Texts;
  onChange: (next: Pick<RatbagLed, "mode" | "color" | "brightness">) => void;
}) {
  // Follow the slider on screen, but only write to the mouse when it is let go
  const [brightness, setBrightness] = useState(led.brightness);
  useEffect(() => setBrightness(led.brightness), [led.brightness]);
  const current = { mode: led.mode, color: led.color, brightness: led.brightness };
  const modes = led.modes.filter((m) => m < t.ledModes.length);
  const commitBrightness = () => brightness !== led.brightness && onChange({ ...current, brightness });

  return (
    <SettingRow
      icon={Lightbulb}
      title={title}
      help={t.ratbagLightHelp}
      control={
        <Choice
          value={led.mode}
          options={modes.map((m) => ({ value: m, label: t.ledModes[m] }))}
          disabled={saving}
          onChange={(mode) => onChange({ ...current, mode })}
        />
      }
    >
      {led.mode !== 0 && (
        <div className="flex items-center gap-3 ps-[50px] text-[12px] text-[#86868B]">
          {led.color_depth !== 0 && led.mode !== 2 && (
            <label className="flex items-center gap-2">
              {t.ratbagColor}
              <input
                type="color"
                value={toHex(led.color, led.color_depth)}
                disabled={saving}
                onChange={(e) => onChange({ ...current, color: fromHex(e.target.value, led.color_depth) })}
                className="w-8 h-6 rounded cursor-pointer bg-transparent"
              />
            </label>
          )}
          <span>{t.ratbagBrightness}</span>
          <input
            type="range"
            aria-label={t.ratbagBrightness}
            min={0}
            max={255}
            value={brightness}
            disabled={saving}
            onChange={(e) => setBrightness(Number(e.target.value))}
            onPointerUp={commitBrightness}
            onKeyUp={commitBrightness}
            onBlur={commitBrightness}
            className="flex-1 accent-[#007AFF] cursor-pointer"
          />
        </div>
      )}
    </SettingRow>
  );
}

/**
 * What a gaming mouse of any brand stores in itself, through ratbagd: DPI steps, report rate and
 * lights. Nothing when ratbagd is not installed or does not know the mouse.
 */
export function RatbagPanel({
  deviceId,
  saving,
  t,
  write,
}: {
  deviceId: string;
  saving: boolean;
  t: Texts;
  write: (action: () => Promise<void>) => void;
}) {
  const [settings, setSettings] = useState<RatbagSettings | null>(null);
  const load = useCallback(async () => {
    try {
      setSettings(await invoke<RatbagSettings | null>("get_ratbag_settings", { deviceId }));
    } catch {
      setSettings(null); // an older service, or ratbagd went away: nothing to show
    }
  }, [deviceId]);
  useEffect(() => {
    void load();
  }, [load]);

  if (!settings) return null;
  const change = (c: RatbagChange) =>
    write(async () => {
      await invoke("set_ratbag", { deviceId, change: c });
      await load();
    });

  const steps = settings.resolutions.filter((r) => !r.disabled);
  const active = steps.find((r) => r.active) ?? steps[0];
  const canSetRate = settings.report_rate !== null && settings.report_rates.length > 1;

  return (
    <>
      {(active || canSetRate) && (
        <Section title={t.ratbagSection}>
          {active && (
            <SettingRow
              icon={Gauge}
              title={t.ratbagDpi}
              help={steps.length > 1 ? t.ratbagDpiHelp : t.ratbagDpiOneHelp}
              control={
                steps.length > 1 ? (
                  <Choice
                    value={active.index}
                    options={steps.map((r) => ({ value: r.index, label: String(r.dpi) }))}
                    disabled={saving}
                    onChange={(resolution) => change({ type: "active_resolution", resolution })}
                  />
                ) : undefined
              }
            >
              {settings.dpi_choices.length > 0 && (
                <div className="flex items-center gap-3 ps-[50px] text-[12px] text-[#86868B]">
                  <span>{t.ratbagStepValue}</span>
                  <select
                    value={active.dpi}
                    disabled={saving}
                    onChange={(e) => change({ type: "dpi", resolution: active.index, dpi: Number(e.target.value) })}
                    className={selectClass}
                  >
                    {settings.dpi_choices.map((dpi) => (
                      <option key={dpi} value={dpi}>
                        {ltr(`${dpi} DPI`)}
                      </option>
                    ))}
                  </select>
                </div>
              )}
            </SettingRow>
          )}
          {canSetRate && settings.report_rate !== null && (
            <SettingRow
              icon={Activity}
              title={t.ratbagRate}
              help={t.ratbagRateHelp}
              control={
                <Choice
                  value={settings.report_rate}
                  options={settings.report_rates.map((hz) => ({ value: hz, label: ltr(`${hz} Hz`) }))}
                  disabled={saving}
                  onChange={(hz) => change({ type: "report_rate", hz })}
                />
              }
            />
          )}
        </Section>
      )}
      {settings.leds.length > 0 && (
        <Section title={t.ratbagLights}>
          {settings.leds.map((led) => (
            <LightRow
              key={led.index}
              led={led}
              title={settings.leds.length > 1 ? `${t.ratbagLight} ${led.index + 1}` : t.ratbagLight}
              saving={saving}
              t={t}
              onChange={(next) => change({ type: "led", led: led.index, ...next })}
            />
          ))}
        </Section>
      )}
    </>
  );
}
