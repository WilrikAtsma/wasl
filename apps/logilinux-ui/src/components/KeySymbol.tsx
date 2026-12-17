import type { ReactNode, SVGProps } from "react";
import {
  ArrowLeft,
  ArrowRight,
  Circle,
  FastForward,
  Gauge,
  Lock,
  Mouse,
  Move,
  Rewind,
  Smile,
  Sun,
  Volume1,
  Volume2,
  VolumeX,
} from "lucide-react";

type SvgProps = SVGProps<SVGSVGElement>;
type Symbol = (props: SvgProps) => ReactNode;

const Draw = (props: SvgProps) => (
  <svg
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    strokeWidth={2}
    strokeLinecap="round"
    strokeLinejoin="round"
    {...props}
  />
);

/** Keys that carry a word instead of a symbol, printed in lower case like on the keyboard. */
const words =
  (...lines: string[]): Symbol =>
  (props) => (
    <Draw {...props}>
      {lines.map((line, i) => (
        <text
          key={line}
          x={12}
          y={12 + (i - (lines.length - 1) / 2) * 9}
          fontSize={line.length > 5 ? 7.6 : 8.6}
          fontWeight={500}
          textAnchor="middle"
          dominantBaseline="central"
          fill="currentColor"
          stroke="none"
        >
          {line}
        </text>
      ))}
    </Draw>
  );

const AiKey: Symbol = (props) => (
  <Draw {...props}>
    <path d="M13 4H6a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-6" />
    <path d="M12 8.5l1.1 2.9 2.9 1.1-2.9 1.1L12 16.5l-1.1-2.9L8 12.5l2.9-1.1z" fill="currentColor" />
    <path d="M19 2.5l.8 1.9 1.9.8-1.9.8-.8 1.9-.8-1.9-1.9-.8 1.9-.8z" fill="currentColor" strokeWidth={1} />
  </Draw>
);

/** The symbols as they are printed on the keys, so a row can be matched with the real keyboard. */
const SYMBOLS: Record<number, Symbol> = {
  82: (p) => <Mouse {...p} />,
  83: (p) => <ArrowLeft {...p} />,
  86: (p) => <ArrowRight {...p} />,
  111: (p) => <Lock {...p} />,
  195: (p) => <Move {...p} />,
  196: (p) => (
    <Draw {...p}>
      <rect x={8} y={2} width={8} height={12} rx={4} />
      <path d="M12 5.5v3M7 19h10M14.5 16.5L17 19l-2.5 2.5M9.5 16.5L7 19l2.5 2.5" />
    </Draw>
  ),
  199: (p) => (
    <Draw {...p}>
      <circle cx={12} cy={12} r={3} />
      <path d="M12 5.5v1M12 17.5v1M5.5 12h1M17.5 12h1M7.4 7.4l.7.7M15.9 15.9l.7.7M7.4 16.6l.7-.7M15.9 8.1l.7-.7" />
    </Draw>
  ),
  200: (p) => <Sun {...p} />,
  224: (p) => (
    <Draw {...p}>
      <rect x={2} y={5} width={11} height={7} rx={1} />
      <rect x={7} y={15} width={6} height={4} rx={1} />
      <rect x={16} y={8} width={6} height={11} rx={1} />
    </Draw>
  ),
  228: (p) => <Rewind {...p} fill="currentColor" />,
  229: (p) => (
    <Draw {...p}>
      <path d="M4 6l9 6-9 6z" fill="currentColor" />
      <path d="M16.5 6v12M20.5 6v12" />
    </Draw>
  ),
  230: (p) => <FastForward {...p} fill="currentColor" />,
  231: (p) => <VolumeX {...p} />,
  232: (p) => <Volume1 {...p} />,
  233: (p) => <Volume2 {...p} />,
  253: (p) => <Gauge {...p} />,
  259: (p) => (
    <Draw {...p}>
      <circle cx={9} cy={9} r={4} />
      <path d="M2.5 20c.6-4 3.2-5.5 6.5-5.500s5.9 1.5 6.5 5.500M16.5 5.500c1.3 2 1.3 5 0 7M19.8 3.500c2.2 3.2 2.2 7.8 0 11" />
    </Draw>
  ),
  264: (p) => <Smile {...p} />,
  265: (p) => (
    <Draw {...p}>
      {[2, 9.5, 17].map((x) =>
        [5.5, 13.5].map((y) => <rect key={`${x}-${y}`} x={x} y={y} width={5} height={5} rx={1} />)
      )}
    </Draw>
  ),
  266: (p) => (
    <Draw {...p}>
      <path d="M4 8V5a1 1 0 0 1 1-1h2M11 4h3M18 4h1a1 1 0 0 1 1 1v2M20 11v3M20 18v1a1 1 0 0 1-1 1h-1" />
      <path d="M3 13h2l1-1.500h4L11 13h2a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1z" fill="currentColor" />
      <circle cx={8} cy={16.3} r={1.6} fill="#2C2C2E" stroke="none" />
    </Draw>
  ),
  278: words("insert"),
  280: words("home"),
  281: words("end"),
  282: words("page", "up"),
  283: words("page", "down"),
  284: (p) => (
    <Draw {...p}>
      <rect x={6} y={3} width={6} height={11} rx={3} />
      <path d="M3 11.500a6 6 0 0 0 12 0M9 17.500V21M18.5 9.500l4 4M22.5 9.500l-4 4" />
    </Draw>
  ),
  419: (p) => <Circle {...p} />,
  428: (p) => (
    <Draw {...p}>
      <rect x={1.5} y={7} width={10.5} height={10} rx={2} />
      <path d="M12 11l4-2.500v7L12 13M19 10l4 4M23 10l-4 4" />
    </Draw>
  ),
  429: AiKey,
  436: AiKey,
};

const Unknown: Symbol = (props) => (
  <Draw {...props}>
    <path d="M8.5 9a3.5 3.5 0 1 1 5.3 3c-1.2.7-1.8 1.3-1.8 2.5M12 18.5v.1" />
  </Draw>
);

export function KeySymbol({ cid, ...props }: { cid: number } & SvgProps) {
  return (SYMBOLS[cid] ?? Unknown)(props);
}

/** A small key with its printed symbol, shown next to the key's name. */
export function KeyCap({ cid, fKey, active }: { cid: number; fKey: number; active: boolean }) {
  return (
    <span
      aria-hidden
      dir="ltr"
      className={`relative w-11 h-9 shrink-0 rounded-lg flex items-center justify-center border shadow-sm transition-colors ${
        active
          ? "bg-[#007AFF] border-[#007AFF] text-white"
          : "bg-[#2C2C2E] dark:bg-[#3A3A3C] border-black/20 dark:border-white/[0.14] text-white"
      }`}
    >
      <KeySymbol cid={cid} width={cid >= 278 && cid <= 283 ? 34 : 18} height={cid >= 278 && cid <= 283 ? 34 : 18} />
      {fKey > 0 && (
        <span className="absolute bottom-[1px] end-1 text-[8px] leading-[10px] font-medium text-white/70">
          F{fKey}
        </span>
      )}
    </span>
  );
}
