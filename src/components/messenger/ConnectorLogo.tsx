import { MessageSquare, Smartphone } from "lucide-react";
import type { MessagingConnectorKind } from "../../lib/api";

export function ConnectorLogo({
  kind,
  size = 36,
}: {
  readonly kind: MessagingConnectorKind;
  readonly size?: number;
}) {
  switch (kind) {
    case "telegram":
      return (
        <svg
          width={size}
          height={size}
          viewBox="0 0 24 24"
          fill="none"
          aria-hidden="true"
          style={{ flexShrink: 0, display: "block" }}
        >
          <circle cx="12" cy="12" r="12" fill="#26A5E4" />
          <path
            d="M17.34 7.06L15.32 16.58C15.17 17.25 14.77 17.42 14.21 17.1L11.14 14.84L9.66 16.26C9.5 16.43 9.36 16.57 9.04 16.57L9.26 13.45L14.94 8.32C15.19 8.1 14.89 7.98 14.56 8.2L7.54 12.62L4.52 11.68C3.86 11.47 3.85 11.02 4.66 10.7L16.47 6.15C17.02 5.95 17.5 6.28 17.34 7.06Z"
            fill="#FFFFFF"
          />
        </svg>
      );

    case "matrix":
      return (
        <svg
          width={size}
          height={size}
          viewBox="0 0 24 24"
          fill="none"
          aria-hidden="true"
          style={{ flexShrink: 0, display: "block" }}
        >
          <rect width="24" height="24" rx="5.5" fill="#FFFFFF" />
          <path d="M5.2 4.5H3.3V19.5H5.2" stroke="#111111" strokeWidth="1.45" strokeLinecap="square" />
          <path d="M18.8 4.5H20.7V19.5H18.8" stroke="#111111" strokeWidth="1.45" strokeLinecap="square" />
          <path
            d="M7.15 15.6V9.2H8.85V10.1H8.88C9.24 9.5 9.83 9.02 10.67 9.02C11.45 9.02 12.02 9.4 12.33 10.06C12.74 9.42 13.41 9.02 14.27 9.02C15.68 9.02 16.55 9.93 16.55 11.55V15.6H14.78V11.88C14.78 11 14.37 10.48 13.68 10.48C13.02 10.48 12.56 10.97 12.56 11.79V15.6H10.96V11.88C10.96 11 10.55 10.48 9.86 10.48C9.2 10.48 8.76 10.98 8.76 11.79V15.6H7.15Z"
            fill="#111111"
          />
        </svg>
      );

    case "zulip":
      return (
        <svg
          width={size}
          height={size}
          viewBox="0 0 24 24"
          fill="none"
          aria-hidden="true"
          style={{ flexShrink: 0, display: "block" }}
        >
          <defs>
            <linearGradient id="zetoZulipGrad" x1="12" y1="0" x2="12" y2="24" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#72B1F9" />
              <stop offset="100%" stopColor="#5865F2" />
            </linearGradient>
          </defs>
          <circle cx="12" cy="12" r="12" fill="url(#zetoZulipGrad)" />
          <path
            d="M17.3 7.6C17.3 8.1 17.07 8.58 16.67 8.91L12.66 12.35C12.52 12.47 12.36 12.26 12.47 12.11L13.78 9.65C13.86 9.5 13.75 9.33 13.58 9.33H8.3C7.42 9.33 6.7 8.56 6.7 7.6C6.7 6.64 7.42 5.87 8.3 5.87H15.7C16.58 5.87 17.3 6.64 17.3 7.6ZM8.3 14.67H13.58C13.75 14.67 13.86 14.5 13.78 14.35L12.47 11.89C12.36 11.74 12.52 11.53 12.66 11.65L16.67 15.09C17.07 15.42 17.3 15.9 17.3 16.4C17.3 17.36 16.58 18.13 15.7 18.13H8.3C7.42 18.13 6.7 17.36 6.7 16.4C6.7 15.44 7.42 14.67 8.3 14.67Z"
            fill="#FFFFFF"
          />
        </svg>
      );

    case "signal":
      return (
        <svg
          width={size}
          height={size}
          viewBox="0 0 24 24"
          fill="none"
          aria-hidden="true"
          style={{ flexShrink: 0, display: "block" }}
        >
          <rect width="24" height="24" rx="6" fill="#3A76F0" />
          <path
            d="M12 4.5C16.14 4.5 19.5 7.86 19.5 12C19.5 16.14 16.14 19.5 12 19.5C10.56 19.5 9.21 19.09 8.07 18.39L5.2 19.14L5.98 16.36C5.05 15.14 4.5 13.63 4.5 12C4.5 7.86 7.86 4.5 12 4.5Z"
            stroke="#FFFFFF"
            strokeWidth="1.2"
            strokeDasharray="2.3 1.75"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
          <path
            d="M12 6.4C15.09 6.4 17.6 8.91 17.6 12C17.6 15.09 15.09 17.6 12 17.6C10.87 17.6 9.81 17.26 8.93 16.68L6.8 17.23L7.37 15.15C6.76 14.24 6.4 13.16 6.4 12C6.4 8.91 8.91 6.4 12 6.4Z"
            fill="#FFFFFF"
          />
        </svg>
      );

    case "mobile_companion":
      return <Smartphone size={Math.round(size * 0.65)} style={{ color: "var(--accent)", flexShrink: 0 }} />;

    default:
      return <MessageSquare size={Math.round(size * 0.65)} style={{ color: "var(--accent)", flexShrink: 0 }} />;
  }
}
