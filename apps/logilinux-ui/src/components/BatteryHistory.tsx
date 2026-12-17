import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { BatteryHistoryData, BatteryPoint, DeviceView } from "../types";
import type { Lang, TRANSLATIONS } from "../i18n";
import { Segmented } from "./ui";

type Texts = (typeof TRANSLATIONS)["en" | "ar"];

const DAY = 86_400;
const WIDTH = 680;
const LEFT = 52;
const RIGHT = WIDTH - 44;

/** Light from which Logitech says the keyboard charges. */
const CHARGES_FROM_LUX = 200;

interface Props {
  device: DeviceView;
  solar: boolean;
  daemonConnected: boolean;
  /** Anything that changes when there may be new data. */
  refreshKey: unknown;
  lang: Lang;
  t: Texts;
}

export function BatteryHistory({ device, solar, daemonConnected, refreshKey, lang, t }: Props) {
  const [days, setDays] = useState(7);
  const [loaded, setLoaded] = useState<{ days: number; to: number; data: BatteryHistoryData } | null>(null);
  const [hovered, setHovered] = useState<number | null>(null);
  const [asTable, setAsTable] = useState(false);

  useEffect(() => {
    let current = true;
    invoke<BatteryHistoryData>("battery_history", { deviceId: device.id, deviceName: device.name, days })
      .then((data) => {
        if (!current) return;
        setHovered(null);
        setLoaded({ days, to: Date.now() / 1000, data });
      })
      .catch(() => {});
    return () => {
      current = false;
    };
  }, [device.id, device.name, days, refreshKey]);

  // Devices that only know "full" or "low" have no percentage to show
  const steps = device.battery_percent < 0;
  const show = (percent: number) => {
    if (!steps) return `${percent}%`;
    const level = percent > 80 ? "Full" : percent > 30 ? "Good" : percent > 5 ? "Low" : "Critical";
    return t.batteryLevels[level];
  };
  const when = useMemo(
    () => new Intl.DateTimeFormat(lang, { weekday: "short", day: "numeric", month: "short", hour: "2-digit", minute: "2-digit", hourCycle: "h23" }),
    [lang]
  );
  const timeOf = (p: BatteryPoint) => when.format(p.time * 1000);

  const points = loaded?.data.points ?? [];
  const trend = steps ? null : (loaded?.data.trend ?? null);
  const hasLight = points.some((p) => p.lux !== null);
  const hasCharging = points.some((p) => p.charging);
  const last = [...points].reverse().find((p) => p.percent !== null);
  // Not the graph's last point: that is the middle value of up to 15 hours
  const live = steps ? t.batteryLevels[device.battery_level] : `${device.battery_percent}%`;
  const axis = loaded && { from: loaded.to - loaded.days * DAY, to: loaded.to, days: loaded.days };
  const chart = axis && { points, axis, hovered, onHover: setHovered, lang };

  return (
    <div className="space-y-4 pb-8">
      <div className="flex items-center justify-between gap-3">
        <Segmented
          value={days}
          options={[
            { value: 1, label: t.historyDay },
            { value: 7, label: t.historyWeek },
            { value: 30, label: t.historyMonth },
            { value: 90, label: t.historyQuarter },
          ]}
          onChange={setDays}
        />
        {points.length > 0 && (
          <button
            type="button"
            onClick={() => setAsTable((on) => !on)}
            className="text-[12px] font-medium text-[#007AFF] dark:text-[#4DA3FF] cursor-pointer"
          >
            {asTable ? t.historyShowGraph : t.historyShowTable}
          </button>
        )}
      </div>

      <div className="grid grid-cols-3 gap-3">
        <Tile label={t.historyNow} value={live ?? (last ? show(last.percent!) : "–")} />
        {steps ? (
          <p className="col-span-2 self-center px-2 text-[12.5px] text-[#86868B]">{t.historySteps}</p>
        ) : (
          <>
        <Tile
          label={t.historyPerDay}
          value={trend ? `${trend.per_day > 0 ? "+" : "−"}${Math.abs(trend.per_day).toFixed(0)}%` : "–"}
          note={trend ? undefined : t.historyNoTrend}
        />
        <Tile
          label={trend && trend.per_day > 0 ? t.historyFullIn : t.historyEmptyIn}
          value={trend ? duration(trend.days_left, lang) : "–"}
          note={trend ? t.historyAtThisPace : undefined}
        />
          </>
        )}
      </div>

      {!chart ? null : points.length === 0 ? (
        <Card title={t.battery}>
          <p className="py-8 text-center text-[13px] text-[#86868B]">
            {daemonConnected ? t.historyEmpty : t.historyNeedsDaemon}
          </p>
        </Card>
      ) : asTable ? (
        <Card title={t.battery}>
          <div className="max-h-96 overflow-y-auto">
            <table className="w-full text-[12.5px] text-start tabular-nums">
              <thead className="text-[#86868B]">
                <tr>
                  <th className="py-1.5 font-medium text-start">{t.historyTime}</th>
                  <th className="py-1.5 font-medium text-start">{t.battery}</th>
                  {hasLight && <th className="py-1.5 font-medium text-start">{t.historyLight}</th>}
                </tr>
              </thead>
              <tbody>
                {[...points].reverse().map((p) => (
                  <tr key={p.time} className="border-t border-black/[0.06] dark:border-white/[0.07]">
                    <td className="py-1.5">{timeOf(p)}</td>
                    <td className="py-1.5">{describe(p, show, t)}</td>
                    {hasLight && <td className="py-1.5">{p.lux === null ? "" : `≈ ${p.lux} lux`}</td>}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </Card>
      ) : (
        <>
          <Card
            title={t.battery}
            legend={
              hasCharging && (
                <span className="inline-flex items-center gap-1.5 text-[11.5px] text-[#6E6E73] dark:text-[#98989D]">
                  <span className="w-4 h-1.5 rounded-full bg-[#34C759] dark:bg-[#30D158]" />
                  {t.chargingStates.Charging}
                </span>
              )
            }
          >
            <Chart
              {...chart}
              label={t.battery}
              value={(p) => p.percent}
              max={100}
              ticks={
                steps
                  ? [10, 55, 100].map((v) => ({ v, text: show(v) }))
                  : [0, 50, 100].map((v) => ({ v, text: `${v}%` }))
              }
              endLabel={last ? show(last.percent!) : ""}
              colors="stroke-[#007AFF] dark:stroke-[#0A84FF] fill-[#007AFF] dark:fill-[#0A84FF]"
              showCharging
              tooltip={(p) => (
                <>
                  <div className="font-semibold">{describe(p, show, t)}</div>
                  {p.lux !== null && <div className="font-semibold">≈ {p.lux} lux</div>}
                  <div className="text-[#86868B]">{timeOf(p)}</div>
                </>
              )}
            />
          </Card>

          {solar && (
            <Card
              title={t.historyLight}
              legend={
                hasLight && (
                  <span className="inline-flex items-center gap-1.5 text-[11.5px] text-[#6E6E73] dark:text-[#98989D]">
                    <span className="w-5 border-t-[1.5px] border-dashed border-[#86868B]" />
                    {t.historyChargesFrom}
                  </span>
                )
              }
            >
              {hasLight ? (
                <LightChart {...chart} t={t} describe={(p) => describe(p, show, t)} timeOf={timeOf} />
              ) : (
                <p className="py-6 text-center text-[13px] text-[#86868B]">{t.historyLightEmpty}</p>
              )}
            </Card>
          )}
        </>
      )}
    </div>
  );
}

function describe(p: BatteryPoint, show: (percent: number) => string, t: Texts): string {
  const parts = [p.percent === null ? "" : show(p.percent), p.charging ? t.chargingStates.Charging : ""];
  return parts.filter(Boolean).join(" • ") || "–";
}

/** "2 days" or, for less than a day and a half, "30 hours". */
function duration(days: number, lang: Lang): string {
  const [amount, unit] = days < 1.5 ? [Math.max(1, Math.round(days * 24)), "hour"] : [Math.round(days), "day"];
  return `≈ ${new Intl.NumberFormat(lang, { style: "unit", unit, unitDisplay: "long" }).format(amount)}`;
}

function Tile({ label, value, note }: { label: string; value: string; note?: string }) {
  return (
    <div className="px-4 py-3 rounded-2xl bg-white dark:bg-[#242426] border border-black/[0.06] dark:border-white/[0.08]">
      <div className="text-[12px] text-[#86868B]">{label}</div>
      <div className="text-[20px] font-semibold">{value}</div>
      {note && <div className="text-[11.5px] text-[#86868B]">{note}</div>}
    </div>
  );
}

function Card({ title, legend, children }: { title: string; legend?: ReactNode; children: ReactNode }) {
  return (
    <section className="px-4 py-3.5 rounded-2xl bg-white dark:bg-[#242426] border border-black/[0.06] dark:border-white/[0.08] space-y-2">
      <div className="flex items-center justify-between">
        <h2 className="text-[13.5px] font-medium">{title}</h2>
        {legend}
      </div>
      {children}
    </section>
  );
}

interface Axis {
  from: number;
  to: number;
  days: number;
}

interface ChartProps {
  points: BatteryPoint[];
  axis: Axis;
  hovered: number | null;
  onHover: (index: number | null) => void;
  lang: Lang;
}

function LightChart({
  t,
  describe,
  timeOf,
  ...chart
}: ChartProps & { t: Texts; describe: (p: BatteryPoint) => string; timeOf: (p: BatteryPoint) => string }) {
  const highest = Math.max(...chart.points.map((p) => p.lux ?? 0));
  const step = highest > 4000 ? 5000 : highest > 1600 ? 1000 : 500;
  const max = Math.max(1000, Math.ceil(highest / step) * step);
  const last = [...chart.points].reverse().find((p) => p.lux !== null);
  const number = new Intl.NumberFormat(chart.lang);
  return (
    <Chart
      {...chart}
      label={t.historyLight}
      value={(p) => p.lux}
      max={max}
      ticks={[0, max / 2, max].map((v) => ({ v, text: number.format(v) }))}
      endLabel={last ? number.format(last.lux!) : ""}
      colors="stroke-[#C26A00] dark:stroke-[#D98200] fill-[#C26A00] dark:fill-[#D98200]"
      reference={CHARGES_FROM_LUX}
      tooltip={(p) => (
        <>
          <div className="font-semibold">{p.lux === null ? "–" : `≈ ${p.lux} lux`}</div>
          <div>{describe(p)}</div>
          <div className="text-[#86868B]">{timeOf(p)}</div>
        </>
      )}
    />
  );
}

/** Round times for the horizontal axis: hours for a day, days otherwise. */
function timeTicks({ from, to, days }: Axis, lang: Lang): { at: number; text: string }[] {
  const format = new Intl.DateTimeFormat(
    lang,
    days === 1 ? { hour: "2-digit", minute: "2-digit", hourCycle: "h23" } : days === 7 ? { weekday: "short" } : { day: "numeric", month: "short" }
  );
  const date = new Date(to * 1000);
  date.setMinutes(0, 0, 0);
  date.setHours(days === 1 ? Math.floor(date.getHours() / 6) * 6 : 0);
  const ticks = [];
  while (date.getTime() / 1000 > from) {
    ticks.unshift({ at: date.getTime() / 1000, text: format.format(date) });
    if (days === 1) date.setHours(date.getHours() - 6);
    else date.setDate(date.getDate() - (days === 7 ? 1 : days === 30 ? 6 : 18));
  }
  return ticks;
}

function Chart({
  points,
  axis,
  hovered,
  onHover,
  lang,
  label,
  value,
  max,
  ticks,
  endLabel,
  colors,
  reference,
  showCharging,
  tooltip,
}: ChartProps & {
  label: string;
  value: (p: BatteryPoint) => number | null;
  max: number;
  ticks: { v: number; text: string }[];
  endLabel: string;
  colors: string;
  reference?: number;
  showCharging?: boolean;
  tooltip: (p: BatteryPoint) => ReactNode;
}) {
  const svg = useRef<SVGSVGElement>(null);
  const [pointerInside, setPointerInside] = useState(false);
  const top = 12;
  const bottom = 152;
  const x = (time: number) => LEFT + ((time - axis.from) / (axis.to - axis.from)) * (RIGHT - LEFT);
  const y = (v: number) => bottom - (v / max) * (bottom - top);

  // Break the line where the value is unknown, instead of inventing it
  const lines: { x: number; y: number }[][] = [[]];
  for (const p of points) {
    const v = value(p);
    if (v === null) lines.push([]);
    else lines[lines.length - 1].push({ x: x(p.time), y: y(v) });
  }
  const runs = lines.filter((line) => line.length > 0);
  const end = runs.at(-1)?.at(-1);
  const path = (line: { x: number; y: number }[]) =>
    line.map((p, i) => `${i ? "L" : "M"}${p.x.toFixed(1)} ${p.y.toFixed(1)}`).join("");
  // With few measurements, show where they are: the line between them is only a guess
  const dots = end ? [end] : [];
  if (points.length <= 40) {
    for (const p of runs.flat().reverse()) {
      if (dots[dots.length - 1].x - p.x >= 14) dots.push(p);
    }
  }

  const point = hovered === null ? null : points[hovered];
  const pointValue = point && value(point);
  const pointX = point && x(point.time);

  const nearest = (clientX: number) => {
    const box = svg.current!.getBoundingClientRect();
    const at = ((clientX - box.left) / box.width) * WIDTH;
    let best = 0;
    points.forEach((p, i) => {
      if (Math.abs(x(p.time) - at) < Math.abs(x(points[best].time) - at)) best = i;
    });
    return best;
  };

  return (
    <div dir="ltr" className="relative">
      <svg
        ref={svg}
        viewBox={`0 0 ${WIDTH} 178`}
        role="img"
        aria-label={`${label}: ${endLabel}`}
        tabIndex={0}
        className="w-full outline-none focus-visible:ring-2 ring-[#007AFF]/50 rounded-lg"
        onPointerMove={(e) => {
          setPointerInside(true);
          onHover(nearest(e.clientX));
        }}
        onPointerLeave={() => {
          setPointerInside(false);
          onHover(null);
        }}
        onFocus={() => setPointerInside(true)}
        onBlur={() => {
          setPointerInside(false);
          onHover(null);
        }}
        onKeyDown={(e) => {
          const move = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
          if (!move) return;
          e.preventDefault();
          onHover(Math.max(0, Math.min(points.length - 1, (hovered ?? points.length) + move)));
        }}
      >
        {ticks.map(({ v, text }) => (
          <g key={v}>
            <line x1={LEFT} x2={RIGHT} y1={y(v)} y2={y(v)} className="stroke-black/[0.08] dark:stroke-white/[0.09]" />
            <text x={LEFT - 8} y={y(v)} textAnchor="end" dominantBaseline="central" fontSize={11} className="fill-[#86868B]">
              {text}
            </text>
          </g>
        ))}
        {timeTicks(axis, lang).map(({ at, text }) => (
          <text key={at} x={x(at)} y={bottom + 18} textAnchor="middle" fontSize={11} className="fill-[#86868B]">
            {text}
          </text>
        ))}

        {reference !== undefined && (
          <line
            x1={LEFT}
            x2={RIGHT}
            y1={y(reference)}
            y2={y(reference)}
            strokeWidth={1.5}
            strokeDasharray="6 4"
            className="stroke-[#86868B]"
          />
        )}

        <g className={colors}>
          {runs.map((line, i) => (
            <g key={i}>
              <path
                d={`${path(line)}L${line.at(-1)!.x} ${bottom}L${line[0].x} ${bottom}Z`}
                fillOpacity={0.1}
                stroke="none"
              />
              <path d={path(line)} fill="none" strokeWidth={2} strokeLinejoin="round" strokeLinecap="round" />
            </g>
          ))}
          {dots.map((dot, i) => (
            <circle key={i} cx={dot.x} cy={dot.y} r={4} strokeWidth={2} className="stroke-white dark:stroke-[#242426]" />
          ))}
        </g>

        {showCharging &&
          points.map((p, i) => {
            if (!p.charging) return null;
            const until = points[i + 1]?.time ?? axis.to;
            // At most one bucket long: what happened in a longer gap is unknown
            const width = Math.min(x(until) - x(p.time), ((RIGHT - LEFT) / 144) * 1.5);
            return (
              <rect
                key={p.time}
                x={x(p.time)}
                y={bottom - 5}
                width={Math.max(3, width + 0.5)}
                height={5}
                className="fill-[#34C759] dark:fill-[#30D158]"
              />
            );
          })}

        {end && (
          <text x={end.x + 9} y={end.y} dominantBaseline="central" fontSize={12} fontWeight={600} className="fill-[#1D1D1F] dark:fill-[#F5F5F7]">
            {endLabel}
          </text>
        )}

        {pointX !== null && (
          <line x1={pointX} x2={pointX} y1={top} y2={bottom} className="stroke-[#86868B]" strokeWidth={1} />
        )}
        {pointX !== null && pointValue !== null && (
          <circle cx={pointX} cy={y(pointValue)} r={5} strokeWidth={2} className={`${colors} !stroke-white dark:!stroke-[#242426]`} />
        )}
      </svg>

      {point && pointX !== null && pointerInside && (
        <div
          className="absolute top-0 z-10 px-3 py-2 rounded-xl text-[12px] whitespace-nowrap pointer-events-none bg-white dark:bg-[#3A3A3C] border border-black/[0.1] dark:border-white/[0.14] shadow-lg"
          style={{
            left: `${(pointX / WIDTH) * 100}%`,
            transform: pointX > WIDTH / 2 ? "translateX(calc(-100% - 12px))" : "translateX(12px)",
          }}
        >
          {tooltip(point)}
        </div>
      )}
    </div>
  );
}
