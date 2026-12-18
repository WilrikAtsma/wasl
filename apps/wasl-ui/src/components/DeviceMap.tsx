import type { ReactNode } from "react";
import { controlName } from "../controls";
import { KeySymbol } from "./KeySymbol";

interface MapProps {
  /** Controls this device really has; anything else in the drawing is decoration. */
  cids: Set<number>;
  remapped: Set<number>;
  activeCid: number | null;
  onSelect: (cid: number) => void;
}

/** One clickable control in a drawing. */
function Spot({ cid, map, children }: { cid: number; map: MapProps; children: ReactNode }) {
  return (
    <g
      role="button"
      tabIndex={0}
      aria-label={controlName(cid, "Control")}
      onClick={() => map.onSelect(cid)}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          map.onSelect(cid);
        }
      }}
      className="group cursor-pointer outline-none"
    >
      <title>{controlName(cid, "Control")}</title>
      {children}
    </g>
  );
}

function spotColors(cid: number, map: MapProps): string {
  if (map.activeCid === cid) return "fill-[#0A84FF] stroke-[#6CB8FF]";
  const fill = "fill-[#48484C] group-hover:fill-[#5E5E63] group-focus-visible:fill-[#5E5E63]";
  return `${fill} ${map.remapped.has(cid) ? "stroke-[#0A84FF]" : "stroke-[#6E6E73]"}`;
}

type Key = [x: number, y: number, width: number, height: number, cid?: number];

/** Evenly spaced keys of one row. */
const run = (x: number, y: number, cids: (number | undefined)[], height = 42): Key[] =>
  cids.map((cid, i) => [x + i * 47.5, y, 42, height, cid]);
const blank = (count: number) => Array<undefined>(count).fill(undefined);

// Signature Slim Solar+ (K980). Letters are left out: they differ per language, these keys do not.
const K980: Key[] = [
  [29, 86, 77, 33],
  ...run(112, 86, [199, 200, 224, 265, 259, 264, 266, 228, 229, 230, 231, 232, 233], 33),
  ...run(738, 86, blank(3), 33),
  ...run(887, 86, [419, 284, 428, 111], 33),
  ...run(29, 125, blank(13)),
  [647, 125, 77, 42],
  ...run(738, 125, [278, 280, 282]),
  ...run(887, 125, blank(4)),
  [29, 172, 66, 42],
  ...run(101, 172, blank(12)),
  [671, 172, 53, 42],
  ...run(738, 172, [undefined, 281, 283]),
  ...run(887, 172, blank(3)),
  [1030, 172, 42, 89],
  [29, 219, 78, 42],
  ...run(113, 219, blank(11)),
  [636, 219, 88, 42],
  ...run(887, 219, blank(3)),
  [29, 267, 102, 42],
  ...run(137, 267, blank(10)),
  [612, 267, 112, 42],
  [785, 267, 42, 42],
  ...run(887, 267, blank(3)),
  [1030, 267, 42, 89],
  [29, 314, 63, 42],
  [98, 314, 59, 42],
  [163, 314, 62, 42],
  [231, 314, 286, 42],
  [523, 314, 63, 42],
  [592, 314, 63, 42],
  [661, 314, 63, 42, 429],
  ...run(738, 314, blank(3)),
  [887, 314, 89, 42],
  [982, 314, 42, 42],
];

function K980Map(map: MapProps) {
  return (
    <svg viewBox="8 12 1085 366" className="w-full" fill="none">
      <rect x={13} y={17} width={1075} height={355} rx={28} className="fill-[#3A3B3D] stroke-[#5A5B5E]" strokeWidth={2} />
      <rect x={30} y={31} width={1042} height={44} rx={18} className="fill-[#2A2B2D]" />
      <rect x={235} y={31} width={631} height={44} rx={14} className="fill-[#1D1E24] stroke-[#33343C]" strokeWidth={1.5} />
      {K980.map(([x, y, w, h, cid]) => {
        const box = { x, y, width: w, height: h, rx: 8 };
        if (cid === undefined || !map.cids.has(cid)) {
          return <rect key={`${x}-${y}`} {...box} className="fill-[#222224] stroke-[#19191B]" strokeWidth={1.5} />;
        }
        const size = cid >= 278 && cid <= 283 ? 38 : 24;
        return (
          <Spot key={cid} cid={cid} map={map}>
            <rect {...box} className={spotColors(cid, map)} strokeWidth={map.remapped.has(cid) ? 3.5 : 1.5} />
            <KeySymbol
              cid={cid}
              x={x + (w - size) / 2}
              y={y + (h - size) / 2}
              width={size}
              height={size}
              className="text-white pointer-events-none"
            />
          </Spot>
        );
      })}
    </svg>
  );
}

// Where each MX Master button is, and on which side its label goes
const MX_MASTER: { cid: number; x: number; y: number; w: number; h: number; labelY: number; left?: boolean }[] = [
  { cid: 82, x: 81, y: 32, w: 18, h: 32, labelY: 48 },
  { cid: 196, x: 83, y: 69, w: 14, h: 14, labelY: 88 },
  { cid: 86, x: 40, y: 102, w: 12, h: 20, labelY: 78, left: true },
  { cid: 83, x: 40, y: 125, w: 12, h: 20, labelY: 118, left: true },
  { cid: 195, x: 24, y: 134, w: 13, h: 26, labelY: 158, left: true },
];

function MxMasterMap(map: MapProps) {
  return (
    <svg viewBox="-190 8 560 184" className="w-full max-h-52" fill="none">
      <path d="M46 92 C24 102, 14 138, 30 162 C40 174, 54 174, 62 164 Z" className="fill-[#2F3033] stroke-[#5A5B5E]" strokeWidth={1.5} />
      <path
        d="M90 16 C125 16, 144 46, 144 96 C144 148, 126 184, 90 184 C54 184, 42 150, 42 96 C42 46, 56 16, 90 16 Z"
        className="fill-[#3A3B3D] stroke-[#5A5B5E]"
        strokeWidth={1.5}
      />
      <path d="M90 16V30M90 84V90M45 78Q66 90 90 90T142 78" className="stroke-[#222224]" strokeWidth={1.5} />
      <rect x={42} y={76} width={9} height={22} rx={4.5} className="fill-[#222224]" />
      {MX_MASTER.filter((b) => map.cids.has(b.cid)).map(({ cid, x, y, w, h, labelY, left }) => {
        const active = map.activeCid === cid;
        const edge = left ? x : x + w;
        const labelX = left ? -22 : 172;
        return (
          <Spot key={cid} cid={cid} map={map}>
            <path
              d={`M${edge} ${y + h / 2}L${labelX} ${labelY}`}
              className={active ? "stroke-[#0A84FF]" : "stroke-[#86868B]"}
              strokeWidth={1}
            />
            <rect x={x} y={y} width={w} height={h} rx={5} className={spotColors(cid, map)} strokeWidth={map.remapped.has(cid) ? 2.5 : 1.2} />
            <text
              x={labelX + (left ? -6 : 6)}
              y={labelY}
              textAnchor={left ? "end" : "start"}
              dominantBaseline="central"
              fontSize={12}
              fontWeight={500}
              className={active ? "fill-[#007AFF] dark:fill-[#0A84FF]" : "fill-[#1D1D1F] dark:fill-[#F5F5F7]"}
            >
              {controlName(cid, "Control")}
            </text>
          </Spot>
        );
      })}
    </svg>
  );
}

/** A drawing of the device with clickable controls, or null for devices we have no drawing of. */
export function deviceMapFor(deviceName: string): ((props: MapProps) => ReactNode) | null {
  if (/signature slim solar|k980/i.test(deviceName)) return K980Map;
  if (/mx master/i.test(deviceName)) return MxMasterMap;
  return null;
}
