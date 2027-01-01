import { useEffect, useRef, useState, type ReactNode } from "react";
import { ChevronDown } from "lucide-react";

export interface CustomSelectOption {
  readonly value: string;
  readonly label: string;
  readonly hint?: string;
  readonly description?: string;
}

export function CustomSelect({
  value,
  options,
  onChange,
  ariaLabel,
  block = false,
  openUp = false,
  alignRight = false,
  variant = "default",
  leadingIcon,
  tone = "default",
}: {
  readonly value: string;
  readonly options: readonly CustomSelectOption[];
  readonly onChange: (next: string) => void;
  readonly ariaLabel: string;
  readonly block?: boolean;
  readonly openUp?: boolean;
  readonly alignRight?: boolean;
  readonly variant?: "default" | "ghost";
  readonly leadingIcon?: ReactNode;
  readonly tone?: "default" | "accent" | "warn";
}) {
  const [open, setOpen] = useState(false);
  const wrapRef = useRef<HTMLDivElement>(null);

  const selected = options.find((o) => o.value === value) ?? options[0];

  useEffect(() => {
    if (!open) return;
    function handleOutside(event: MouseEvent) {
      if (wrapRef.current && !wrapRef.current.contains(event.target as Node)) {
        setOpen(false);
      }
    }
    function handleKey(event: KeyboardEvent) {
      if (event.key === "Escape") setOpen(false);
    }
    document.addEventListener("mousedown", handleOutside);
    document.addEventListener("keydown", handleKey);
    return () => {
      document.removeEventListener("mousedown", handleOutside);
      document.removeEventListener("keydown", handleKey);
    };
  }, [open]);

  const toneClass =
    tone === "warn"
      ? " zbSelectTrigger--warn"
      : tone === "accent"
        ? " zbSelectTrigger--accent"
        : "";
  const variantClass = variant === "ghost" ? " zbSelectTrigger--ghost" : "";

  return (
    <div ref={wrapRef} className={`zbSelectWrap${block ? " zbSelectWrap--block" : ""}`}>
      <button
        type="button"
        role="combobox"
        aria-label={ariaLabel}
        aria-expanded={open}
        className={`zbSelectTrigger${toneClass}${variantClass}`}
        onClick={() => setOpen((prev) => !prev)}
      >
        <span
          style={{
            display: "inline-flex",
            alignItems: "center",
            gap: 6,
            overflow: "hidden",
            textOverflow: "ellipsis",
            whiteSpace: "nowrap",
          }}
        >
          {leadingIcon}
          <span>{selected ? selected.label : "Select…"}</span>
        </span>
        <ChevronDown size={13} style={{ flexShrink: 0, opacity: 0.65 }} />
      </button>

      {open ? (
        <div
          role="listbox"
          aria-label={ariaLabel}
          className={`zbSelectMenu${openUp ? " zbSelectMenu--up" : ""}${
            alignRight ? " zbSelectMenu--right" : ""
          }`}
        >
          {options.map((opt) => (
            <button
              key={opt.value}
              type="button"
              role="option"
              aria-selected={opt.value === value}
              className={`zbSelectOption${opt.value === value ? " zbSelectOption--selected" : ""}${
                opt.description ? " zbSelectOption--detailed" : ""
              }`}
              onClick={() => {
                onChange(opt.value);
                setOpen(false);
              }}
            >
              {opt.description ? (
                <span className="zbSelectOptionCol">
                  <span style={{ fontWeight: 500 }}>{opt.label}</span>
                  <span className="zbSelectDesc">{opt.description}</span>
                </span>
              ) : (
                <>
                  <span>{opt.label}</span>
                  {opt.hint ? <span className="zbSelectHint">{opt.hint}</span> : null}
                </>
              )}
            </button>
          ))}
        </div>
      ) : null}
    </div>
  );
}
