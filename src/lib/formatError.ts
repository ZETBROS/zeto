const OS_ERROR_RE = /\s*\(\s*(?:os\s+error|errno|error\s+code|win32\s+error)\s+\d+\s*\)\s*/gi;
const BRACKET_OS_RE = /\s*\[\s*(?:os\s+error|errno)\s+\d+\s*\]\s*/gi;
const TRAILING_OS_RE = /\s*[,;:-]?\s*\b(?:os\s+error|errno)\s+\d+\b\.?\s*$/gi;

/**
 * Removes raw OS / errno numeric codes (e.g. "(os error 2)") from user-facing
 * errors and warnings while keeping a clear, readable explanation.
 */
export function formatUserError(raw: unknown, fallback = "Something went wrong."): string {
  const base =
    typeof raw === "string"
      ? raw
      : raw instanceof Error
        ? raw.message
        : raw !== null && raw !== undefined
          ? String(raw)
          : "";
  const cleaned = base
    .replace(OS_ERROR_RE, " ")
    .replace(BRACKET_OS_RE, " ")
    .replace(TRAILING_OS_RE, "")
    .replace(/\s{2,}/g, " ")
    .replace(/\s+([.,;:!?])/g, "$1")
    .trim();
  if (!cleaned) return fallback;
  return cleaned;
}
