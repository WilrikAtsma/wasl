import { useEffect, useState } from "react";
import { RefreshCw, Zap, ZapOff } from "lucide-react";
import type { Lang, TRANSLATIONS } from "../i18n";

export interface Measured {
  lux: number;
  /** Clock time in ms. */
  at: number;
}

// From Logitech's K980 specifications: charges from 200 lux, over 1000 advised when it is empty
const ENOUGH = 200;
const GREAT = 1000;
/** An older measurement says little about the light now. */
const RECENT_MINUTES = 10;
/** In good light a measurement seldom takes longer than this, in the dark none comes at all. */
const SILENT_MINUTES = 30;
// The keyboard measures at most once a minute
const CHECK_TIMEOUT_MS = 75_000;

/** An old reading, with when it was taken, so it does not look like the light now. */
function lastMeasured(light: Measured, now: number, lang: Lang, t: (typeof TRANSLATIONS)["en" | "ar"]) {
  const at = new Date(light.at);
  const time = at.toLocaleTimeString(lang, { hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
  const day = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const daysAgo = Math.round((day(new Date(now)) - day(at)) / 86_400_000);
  const template = daysAgo === 0 ? t.lightLastToday : daysAgo === 1 ? t.lightLastYesterday : t.lightLastDay;
  const date = at.toLocaleDateString(lang, { day: "numeric", month: "short" });
  return template.replace("{time}", time).replace("{date}", date).replace("{lux}", String(light.lux));
}

/**
 * Whether a solar keyboard charges. It says "discharging" even in full sun and does not measure on
 * request, so this follows from the light it last measured.
 */
export function LightCheck({
  light,
  batteryLow,
  lang,
  t,
  reload,
}: {
  light: Measured | null;
  batteryLow: boolean;
  lang: Lang;
  t: (typeof TRANSLATIONS)["en" | "ar"];
  reload: () => void;
}) {
  const [now, setNow] = useState(Date.now());
  const [checkedFrom, setCheckedFrom] = useState<number | null>(null);
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, []);

  const answered = checkedFrom !== null && light !== null && light.at > checkedFrom;
  const timedOut = checkedFrom !== null && !answered && now - checkedFrom > CHECK_TIMEOUT_MS;
  const checking = checkedFrom !== null && !answered && !timedOut;

  const minutes = light ? Math.floor(Math.max(0, now - light.at) / 60_000) : 0;
  const recent = light !== null && minutes < RECENT_MINUTES;
  const charging = light !== null && light.lux >= ENOUGH && minutes < SILENT_MINUTES;
  const slow = charging && batteryLow && light.lux < GREAT;
  const tone = !recent
    ? "text-[#86868B]"
    : charging && !slow
      ? "text-[#34C759] dark:text-[#30D158]"
      : "text-[#FF9500] dark:text-[#FF9F0A]";

  const title = !recent
    ? charging
      ? t.lightMaybe
      : t.lightMaybeNot
    : !charging
      ? t.lightLow
      : light.lux >= GREAT
        ? t.lightGreat
        : slow
          ? t.lightSlow
          : t.lightEnough;
  const Icon = charging ? Zap : ZapOff;
  const age =
    minutes === 0
      ? t.lightNow
      : minutes < 60
        ? t.lightAgo.replace("{n}", String(minutes))
        : t.lightAgoHours.replace("{n}", String(Math.floor(minutes / 60)));
  const detail = checking
    ? t.lightChecking
    : timedOut
      ? t.lightNoAnswer
      : !light
        ? t.lightHow
        : recent
          ? `≈ ${light.lux} lux • ${age}`
          : lastMeasured(light, now, lang, t);

  return (
    <div className="flex items-center gap-2.5 text-start">
      <Icon className={`w-5 h-5 shrink-0 ${tone} ${checking ? "animate-pulse" : ""}`} />
      <div className="flex-1 min-w-0">
        <div className={`text-[13px] font-medium ${tone}`}>{title}</div>
        <div className="text-[11.5px] text-[#86868B]">{detail}</div>
      </div>
      <button
        type="button"
        disabled={checking}
        onClick={() => {
          setCheckedFrom(Date.now());
          reload();
        }}
        className="inline-flex items-center gap-1.5 shrink-0 px-3 py-1.5 rounded-lg text-[12px] font-medium bg-black/[0.06] dark:bg-white/[0.08] hover:bg-black/[0.1] dark:hover:bg-white/[0.14] transition cursor-pointer disabled:opacity-50"
      >
        <RefreshCw className={`w-3 h-3 ${checking ? "animate-spin" : ""}`} />
        {t.lightCheck}
      </button>
    </div>
  );
}
