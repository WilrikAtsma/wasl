import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  AppWindow,
  ArrowLeftRight,
  ArrowUpDown,
  Keyboard,
  Laptop,
  Mouse,
  MousePointer2,
  MonitorSmartphone,
  Waves,
} from "lucide-react";
import type { DeviceSettingsSnapshot, HostInfo } from "../types";
import type { TRANSLATIONS } from "../i18n";
import { KeyCap } from "./KeySymbol";
import { Section, Segmented, SettingRow, Toggle } from "./ui";

type Texts = (typeof TRANSLATIONS)["en" | "ar"];
type Write = (action: () => Promise<void>, undo?: () => Promise<void>) => void;

interface Props {
  deviceId: string;
  settings: DeviceSettingsSnapshot;
  saving: boolean;
  t: Texts;
  write: Write;
}

export function SettingsPanel({ deviceId, settings, saving, t, write }: Props) {
  const { dpi, smart_shift: wheel, hires_wheel: scroll, thumb_wheel: thumb } = settings;

  /** Write a setting, and write the old values back on undo. */
  function change<T extends object>(command: string, before: T, next: Partial<T>) {
    write(
      () => invoke(command, { deviceId, ...before, ...next }),
      () => invoke(command, { deviceId, ...before })
    );
  }
  const wheelArgs = wheel && { ratchet: wheel.ratchet_mode, threshold: wheel.auto_disengage };

  return (
    <>
      {(dpi || wheel || scroll || thumb) && (
        <Section title={t.pointerSection}>
          {dpi && (
            <SettingRow icon={MousePointer2} title={t.dpiTitle} help={t.dpiHelp}>
              <PointerSpeed
                dpi={dpi}
                t={t}
                onChange={(next) => change("set_dpi", { dpi: dpi.current }, { dpi: next })}
              />
            </SettingRow>
          )}
          {wheel && wheelArgs && (
            <SettingRow
              icon={Mouse}
              title={t.wheelTitle}
              help={wheel.ratchet_mode ? t.wheelClicksHelp : t.wheelFreeHelp}
              control={
                <Segmented
                  value={wheel.ratchet_mode}
                  disabled={saving}
                  options={[
                    { value: true, label: t.wheelClicks },
                    { value: false, label: t.wheelFree },
                  ]}
                  onChange={(ratchet) => change("set_smart_shift", wheelArgs, { ratchet })}
                />
              }
            />
          )}
          {scroll && (
            <>
              <SettingRow
                icon={Waves}
                title={t.smoothTitle}
                help={t.smoothHelp}
                control={
                  <Toggle
                    label={t.smoothTitle}
                    checked={scroll.hires}
                    disabled={saving}
                    onChange={(hires) =>
                      change("set_hires_wheel", { hires: scroll.hires, invert: scroll.invert }, { hires })
                    }
                  />
                }
              />
              <SettingRow
                icon={ArrowUpDown}
                title={t.reverseTitle}
                help={t.reverseHelp}
                control={
                  <Toggle
                    label={t.reverseTitle}
                    checked={scroll.invert}
                    disabled={saving}
                    onChange={(invert) =>
                      change("set_hires_wheel", { hires: scroll.hires, invert: scroll.invert }, { invert })
                    }
                  />
                }
              />
            </>
          )}
          {thumb && (
            <SettingRow
              icon={ArrowLeftRight}
              title={t.sideWheelTitle}
              help={t.sideWheelHelp}
              control={
                <Toggle
                  label={t.sideWheelTitle}
                  checked={thumb.invert}
                  disabled={saving}
                  onChange={(invert) =>
                    change("set_thumb_wheel", { divert: thumb.divert, invert: thumb.invert }, { invert })
                  }
                />
              }
            />
          )}
        </Section>
      )}

      {(settings.fn_inverted !== null || settings.os_platform !== null) && (
        <Section title={t.keyboardSection}>
          {settings.fn_inverted !== null && (
            <SettingRow
              icon={Keyboard}
              title={t.topRowTitle}
              help={settings.fn_inverted ? t.topRowMediaHelp : t.topRowFnHelp}
              control={
                <Segmented
                  value={settings.fn_inverted}
                  disabled={saving}
                  options={[
                    { value: true, label: t.ruleMediaKeys },
                    { value: false, label: t.ruleFnKeys },
                  ]}
                  onChange={(inverted) =>
                    change("set_fn_inversion", { inverted: settings.fn_inverted! }, { inverted })
                  }
                />
              }
            />
          )}
          {settings.os_platform !== null && (
            <SettingRow
              icon={Laptop}
              title={t.osTitle}
              help={t.osHelp}
              control={
                <Segmented
                  value={settings.os_platform}
                  disabled={saving}
                  options={[
                    { value: 0, label: "Linux / Windows" },
                    { value: 1, label: "Mac" },
                  ]}
                  onChange={(platformIdx) =>
                    change("set_os_platform", { platformIdx: settings.os_platform! }, { platformIdx })
                  }
                />
              }
            />
          )}
        </Section>
      )}

      {settings.host_info && (
        <PairedComputers deviceId={deviceId} info={settings.host_info} saving={saving} t={t} write={write} />
      )}
    </>
  );
}

function PointerSpeed({
  dpi,
  t,
  onChange,
}: {
  dpi: NonNullable<DeviceSettingsSnapshot["dpi"]>;
  t: Texts;
  onChange: (next: number) => void;
}) {
  // Follow the slider on screen, but only write to the mouse when it is let go
  const [draft, setDraft] = useState(dpi.current);
  useEffect(() => setDraft(dpi.current), [dpi.current]);
  const commit = () => draft !== dpi.current && onChange(draft);

  return (
    <div className="flex items-center gap-3 ps-[50px] text-[12px] text-[#86868B]">
      <span>{t.slow}</span>
      <input
        type="range"
        aria-label={t.dpiTitle}
        min={dpi.min}
        max={dpi.max}
        step={dpi.step}
        value={draft}
        onChange={(e) => setDraft(Number(e.target.value))}
        onPointerUp={commit}
        onKeyUp={commit}
        onBlur={commit}
        className="flex-1 accent-[#007AFF] cursor-pointer"
      />
      <span>{t.fast}</span>
      <span dir="ltr" className="w-[72px] text-end font-semibold text-[#007AFF] dark:text-[#4DA3FF]">
        {draft} DPI
      </span>
    </div>
  );
}

/**
 * Switching makes the device leave this computer, and only a button on the device brings it back.
 * So: hide it when there is nothing to switch to, and never do it with one click.
 */
function PairedComputers({
  deviceId,
  info,
  saving,
  t,
  write,
}: {
  deviceId: string;
  info: HostInfo;
  saving: boolean;
  t: Texts;
  write: Write;
}) {
  const [asking, setAsking] = useState<number | null>(null);
  const hosts = info.hosts ?? [];
  const others = Array.from({ length: info.num_hosts }, (_, i) => i).filter(
    (i) => i !== info.current_host && (hosts.length === 0 || hosts[i]?.paired)
  );
  if (others.length === 0) return null;
  const nameOf = (i: number) => hosts[i]?.name || `${t.computer} ${i + 1}`;

  return (
    <Section title={t.computersSection}>
      <SettingRow icon={MonitorSmartphone} title={t.computersTitle} help={t.computersHelp}>
        <ul className="ps-[50px] space-y-1.5 text-[13px]">
          {[info.current_host, ...others].sort().map((i) => (
            <li key={i} className="flex items-center gap-2.5 min-h-8">
              <span className="w-5 h-5 shrink-0 rounded-md bg-black/[0.07] dark:bg-white/[0.1] text-[11px] font-semibold flex items-center justify-center">
                {i + 1}
              </span>
              <span className="flex-1 min-w-0 truncate">{nameOf(i)}</span>
              {i === info.current_host ? (
                <span className="text-[12px] text-[#34C759] dark:text-[#30D158] font-medium">{t.thisComputer}</span>
              ) : (
                <button
                  type="button"
                  disabled={saving}
                  onClick={() => setAsking(i)}
                  className="px-3 py-1 rounded-lg text-[12px] font-medium bg-black/[0.06] dark:bg-white/[0.08] hover:bg-black/[0.1] dark:hover:bg-white/[0.14] cursor-pointer disabled:opacity-50"
                >
                  {t.switchTo}
                </button>
              )}
            </li>
          ))}
        </ul>
        {asking !== null && (
          <div className="ms-[50px] px-3.5 py-3 rounded-xl bg-[#FF9500]/10 border border-[#FF9500]/25 space-y-2.5 text-[12.5px] text-[#9A5B00] dark:text-[#FFD60A]">
            <p>
              <strong>{t.switchWarning}</strong> {t.switchBack.replace("{n}", String(info.current_host + 1))}
            </p>
            <div className="flex gap-2">
              <button
                type="button"
                disabled={saving}
                onClick={() => {
                  const hostIdx = asking;
                  setAsking(null);
                  write(() => invoke("set_current_host", { deviceId, hostIdx }));
                }}
                className="px-3 py-1.5 rounded-lg bg-[#FF9500] text-white font-medium cursor-pointer"
              >
                {t.switchConfirm.replace("{name}", nameOf(asking))}
              </button>
              <button
                type="button"
                onClick={() => setAsking(null)}
                className="px-3 py-1.5 rounded-lg bg-black/[0.06] dark:bg-white/[0.1] text-[#1D1D1F] dark:text-[#F5F5F7] font-medium cursor-pointer"
              >
                {t.cancel}
              </button>
            </div>
          </div>
        )}
      </SettingRow>
    </Section>
  );
}

/**
 * Ideas that answer "what can I do with this?", each leading to the place where you set it.
 * An idea goes away once opened or once it is set up: `hidden` holds their keys.
 */
export function TryThis({
  settings,
  cids,
  hidden,
  t,
  onOpen,
}: {
  settings: DeviceSettingsSnapshot;
  cids: Set<number>;
  hidden: Set<string>;
  t: Texts;
  onOpen: (elementId: string, ideaKey: string) => void;
}) {
  const ideas = [
    cids.has(429) && { key: "429", cid: 429, text: t.ideaAi },
    cids.has(195) && { key: "195", cid: 195, text: t.ideaGesture },
    cids.has(83) && { key: "83", cid: 83, text: t.ideaButton },
    cids.has(419) && { key: "419", cid: 419, text: t.ideaActionKey },
    settings.dpi && { key: "app-speed", cid: null, text: t.ideaAppSpeed },
    settings.fn_inverted !== null && { key: "app-keys", cid: null, text: t.ideaAppKeys },
  ]
    .filter((idea) => !!idea)
    .filter((idea) => !hidden.has(idea.key));
  if (ideas.length === 0) return null;

  return (
    <section className="space-y-2">
      <h2 className="px-1 text-[12px] font-semibold uppercase tracking-wide text-[#86868B]">{t.tryThis}</h2>
      <div className="grid grid-cols-3 gap-3">
        {ideas.slice(0, 3).map(({ key, cid, text }) => (
          <button
            key={key}
            type="button"
            onClick={() => onOpen(cid === null ? "per-app" : `control-${cid}`, key)}
            className="p-3.5 rounded-2xl flex flex-col items-start gap-2 text-start bg-white dark:bg-[#242426] border border-black/[0.06] dark:border-white/[0.08] hover:border-[#007AFF]/60 transition cursor-pointer"
          >
            {cid === null ? <AppWindow className="w-9 h-9 p-1.5 text-[#007AFF] dark:text-[#4DA3FF]" /> : <KeyCap cid={cid} fKey={0} active={false} />}
            <span className="text-[12.5px] leading-snug">{text}</span>
            <span className="mt-auto text-[12px] font-medium text-[#007AFF] dark:text-[#4DA3FF]">{t.setUp}</span>
          </button>
        ))}
      </div>
    </section>
  );
}
