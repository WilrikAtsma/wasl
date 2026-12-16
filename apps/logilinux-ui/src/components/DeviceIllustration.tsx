interface Props {
  kind: string;
  name: string;
  hasSolar?: boolean;
  isCritical?: boolean;
}

export function DeviceIllustration({ kind, name, hasSolar, isCritical }: Props) {
  const isKeyboard =
    kind.toLowerCase().includes("keyboard") ||
    name.toLowerCase().includes("solar") ||
    name.toLowerCase().includes("k980");

  const glowColor = isCritical
    ? "rgba(244, 63, 94, 0.35)"
    : hasSolar
      ? "rgba(245, 158, 11, 0.28)"
      : "rgba(34, 211, 238, 0.28)";

  if (isKeyboard) {
    return (
      <div className="relative flex items-center justify-center w-full h-52 select-none">
        <div
          className="absolute w-72 h-36 rounded-full blur-3xl animate-aura pointer-events-none"
          style={{ background: glowColor }}
        />
        <svg
          viewBox="0 0 360 150"
          className="relative w-80 max-w-full drop-shadow-[0_18px_32px_rgba(0,0,0,0.45)]"
          fill="none"
        >
          {/* Outer sleek chassis */}
          <rect
            x="14"
            y="18"
            width="332"
            height="114"
            rx="14"
            className="fill-slate-900 dark:fill-slate-900/95 stroke-slate-600/70"
            strokeWidth="1.5"
          />
          {/* Solar panel strip on top bezel */}
          <defs>
            <linearGradient id="solarGrad" x1="0" y1="0" x2="1" y2="0">
              <stop offset="0%" stopColor="#1e293b" />
              <stop offset="50%" stopColor="#334155" />
              <stop offset="100%" stopColor="#1e293b" />
            </linearGradient>
          </defs>
          <rect
            x="24"
            y="24"
            width="312"
            height="13"
            rx="4"
            fill="url(#solarGrad)"
            className={hasSolar ? "stroke-amber-400/60" : "stroke-slate-700"}
            strokeWidth="1"
          />
          {hasSolar && (
            <rect
              x="26"
              y="26"
              width="308"
              height="9"
              rx="3"
              className="fill-amber-400/20"
            />
          )}
          {/* Easy-switch indicator dots */}
          <circle cx="298" cy="30.5" r="2" className="fill-cyan-400" />
          <circle cx="308" cy="30.5" r="2" className="fill-slate-500" />
          <circle cx="318" cy="30.5" r="2" className="fill-slate-500" />

          {/* Keycap rows */}
          {[46, 62, 78, 94].map((y, rowIdx) =>
            Array.from({ length: 14 }).map((_, colIdx) => (
              <rect
                key={`${rowIdx}-${colIdx}`}
                x={26 + colIdx * 22}
                y={y}
                width="18"
                height="12"
                rx="2.5"
                className="fill-slate-800 stroke-slate-700/80"
                strokeWidth="0.8"
              />
            ))
          )}
          {/* Bottom row with spacebar */}
          <rect x="26" y="110" width="24" height="12" rx="2.5" className="fill-slate-800 stroke-slate-700/80" strokeWidth="0.8" />
          <rect x="54" y="110" width="24" height="12" rx="2.5" className="fill-slate-800 stroke-slate-700/80" strokeWidth="0.8" />
          <rect x="82" y="110" width="128" height="12" rx="3" className="fill-slate-800 stroke-cyan-500/30" strokeWidth="0.9" />
          <rect x="214" y="110" width="24" height="12" rx="2.5" className="fill-slate-800 stroke-slate-700/80" strokeWidth="0.8" />
          <rect x="242" y="110" width="24" height="12" rx="2.5" className="fill-slate-800 stroke-slate-700/80" strokeWidth="0.8" />
          <rect x="270" y="110" width="60" height="12" rx="2.5" className="fill-slate-800 stroke-slate-700/80" strokeWidth="0.8" />
        </svg>
      </div>
    );
  }

  // Ergonomic MX Master style mouse illustration
  return (
    <div className="relative flex items-center justify-center w-full h-52 select-none">
      <div
        className="absolute w-52 h-52 rounded-full blur-3xl animate-aura pointer-events-none"
        style={{ background: glowColor }}
      />
      <svg
        viewBox="0 0 180 200"
        className="relative h-48 drop-shadow-[0_18px_32px_rgba(0,0,0,0.5)]"
        fill="none"
      >
        {/* Thumb rest wing */}
        <path
          d="M42 95 C26 105, 22 138, 38 158 C46 168, 56 170, 62 162 Z"
          className="fill-slate-800/95 stroke-slate-600/70"
          strokeWidth="1.5"
        />
        {/* Main mouse body */}
        <path
          d="M90 16 C125 16, 144 46, 144 96 C144 148, 126 184, 90 184 C54 184, 42 150, 42 96 C42 46, 56 16, 90 16 Z"
          className="fill-slate-900 stroke-slate-600/80"
          strokeWidth="1.8"
        />
        {/* Left/Right click split */}
        <path
          d="M90 16 L90 74 M44 76 Q90 82 142 76"
          className="stroke-slate-700/90"
          strokeWidth="1.3"
        />
        {/* MagSpeed scroll wheel */}
        <rect
          x="83"
          y="34"
          width="14"
          height="28"
          rx="7"
          className="fill-slate-700 stroke-cyan-400/70"
          strokeWidth="1.5"
        />
        {/* Mode shift button */}
        <rect
          x="86"
          y="67"
          width="8"
          height="10"
          rx="3"
          className="fill-slate-700 stroke-slate-500"
          strokeWidth="1"
        />
        {/* Thumb wheel accent */}
        <rect
          x="39"
          y="96"
          width="7"
          height="20"
          rx="3.5"
          className="fill-cyan-500/30 stroke-cyan-400/70"
          strokeWidth="1.2"
        />
        {/* Side buttons */}
        <rect
          x="43"
          y="122"
          width="4"
          height="11"
          rx="2"
          className="fill-slate-600"
        />
        <rect
          x="43"
          y="136"
          width="4"
          height="11"
          rx="2"
          className="fill-slate-600"
        />
      </svg>
    </div>
  );
}
