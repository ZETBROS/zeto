export function ZetoWordmark({
  size = "md",
  showByline = true,
}: {
  readonly size?: "md" | "lg";
  readonly showByline?: boolean;
}) {
  return (
    <span className={`zbZetoBrand zbZetoBrand--${size}`} aria-label="Zeto by ZetBros">
      <span className="zbZetoWord">
        <svg
          className="zbZetoSvg"
          viewBox="0 0 186 72"
          fill="none"
          xmlns="http://www.w3.org/2000/svg"
          aria-hidden="true"
        >
          {/* Warm orange-amber top-left dynamic offset */}
          <g transform="translate(-1.6, -1.3)" fill="#e07c42">
            <path d="M18 12H68L65.5 22.5L30 47.5H59.5L57 58H8L10.5 47.5L46 22.5H15.5L18 12Z" />
            <path d="M78 12H122L119.5 22.5H75.5L78 12Z" />
            <path d="M74 30L88 24.5L86 30.5H114L111.5 40.5H83.5L81.5 47.5H113L110.5 58H67L74 30Z" />
            <path d="M128 12H178L175.5 22.5H158L149 58H136L145 22.5H125.5L128 12Z" />
          </g>

          {/* Teal-cyan bottom-right dynamic offset */}
          <g transform="translate(1.8, 1.5)" fill="#24a6bc">
            <path d="M18 12H68L65.5 22.5L30 47.5H59.5L57 58H8L10.5 47.5L46 22.5H15.5L18 12Z" />
            <path d="M78 12H122L119.5 22.5H75.5L78 12Z" />
            <path d="M74 30L88 24.5L86 30.5H114L111.5 40.5H83.5L81.5 47.5H113L110.5 58H67L74 30Z" />
            <path d="M128 12H178L175.5 22.5H158L149 58H136L145 22.5H125.5L128 12Z" />
          </g>

          {/* Primary geometric sporty ZET letters */}
          <g className="zbZetoSvgMain">
            <path d="M18 12H68L65.5 22.5L30 47.5H59.5L57 58H8L10.5 47.5L46 22.5H15.5L18 12Z" />
            <path d="M78 12H122L119.5 22.5H75.5L78 12Z" />
            <path d="M74 30L88 24.5L86 30.5H114L111.5 40.5H83.5L81.5 47.5H113L110.5 58H67L74 30Z" />
            <path d="M128 12H178L175.5 22.5H158L149 58H136L145 22.5H125.5L128 12Z" />
          </g>

          {/* Teal dynamic speed-wedge accents */}
          <path d="M6 63.4L55 62.1L5.2 67.2Z" fill="#23a3b8" />
          <path d="M130 8.8L180.5 4.4L179.5 8.2Z" fill="#23a3b8" />
        </svg>
        <img
          src="/brand/zetbros-o.png"
          alt="O"
          className="zbZetoO"
          draggable={false}
        />
      </span>
      {showByline ? <span className="zbZetoByline">by ZetBros</span> : null}
    </span>
  );
}
