const FIND_HIGHLIGHT_ALL = "zeto-chat-find";
const FIND_HIGHLIGHT_ACTIVE = "zeto-chat-find-active";

const SKIP_TAGS = new Set([
  "SCRIPT",
  "STYLE",
  "NOSCRIPT",
  "TEXTAREA",
  "INPUT",
  "SELECT",
  "SVG",
  "MATH",
]);

interface HighlightRegistryLike {
  set(name: string, highlight: unknown): void;
  delete(name: string): void;
}

function getHighlightRegistry(): {
  registry: HighlightRegistryLike;
  HighlightCtor: new (...ranges: Range[]) => unknown;
} | null {
  const cssObj = (globalThis as { CSS?: { highlights?: HighlightRegistryLike } }).CSS;
  const ctor = (globalThis as { Highlight?: new (...ranges: Range[]) => unknown }).Highlight;
  if (cssObj?.highlights && typeof ctor === "function") {
    return { registry: cssObj.highlights, HighlightCtor: ctor };
  }
  return null;
}

function isIgnoredElement(el: Element | null): boolean {
  let cur = el;
  while (cur) {
    if (SKIP_TAGS.has(cur.tagName)) return true;
    if (cur.getAttribute("data-find-ignore") === "true") return true;
    if (cur.getAttribute("aria-hidden") === "true") return true;
    if (cur.classList.contains("zbMsgActions")) return true;
    cur = cur.parentElement;
  }
  return false;
}

export function collectChatFindRanges(
  container: HTMLElement | null,
  rawQuery: string,
  maxMatches = 500,
): Range[] {
  const query = rawQuery.trim();
  if (!container || !query) return [];
  const needle = query.toLowerCase();
  const ranges: Range[] = [];
  const walker = document.createTreeWalker(container, NodeFilter.SHOW_TEXT);
  let node = walker.nextNode() as Text | null;
  while (node && ranges.length < maxMatches) {
    const value = node.nodeValue;
    if (value && value.length >= needle.length && !isIgnoredElement(node.parentElement)) {
      const hay = value.toLowerCase();
      let from = 0;
      while (ranges.length < maxMatches) {
        const idx = hay.indexOf(needle, from);
        if (idx === -1) break;
        const end = Math.min(value.length, idx + needle.length);
        if (end > idx) {
          const range = document.createRange();
          range.setStart(node, idx);
          range.setEnd(node, end);
          ranges.push(range);
        }
        from = idx + Math.max(1, needle.length);
      }
    }
    node = walker.nextNode() as Text | null;
  }
  return ranges;
}

export function clearChatFindHighlights(): void {
  const api = getHighlightRegistry();
  if (api) {
    api.registry.delete(FIND_HIGHLIGHT_ALL);
    api.registry.delete(FIND_HIGHLIGHT_ACTIVE);
  }
}

export function applyChatFindHighlights(ranges: readonly Range[], activeIndex: number): void {
  const api = getHighlightRegistry();
  if (api) {
    if (ranges.length === 0) {
      api.registry.delete(FIND_HIGHLIGHT_ALL);
      api.registry.delete(FIND_HIGHLIGHT_ACTIVE);
      return;
    }
    api.registry.set(FIND_HIGHLIGHT_ALL, new api.HighlightCtor(...ranges));
    const safeIdx = ((activeIndex % ranges.length) + ranges.length) % ranges.length;
    api.registry.set(FIND_HIGHLIGHT_ACTIVE, new api.HighlightCtor(ranges[safeIdx]));
    return;
  }
  // Safe fallback if CSS Custom Highlight API is unavailable
  const sel = window.getSelection();
  if (!sel) return;
  if (ranges.length === 0) return;
  const safeIdx = ((activeIndex % ranges.length) + ranges.length) % ranges.length;
  try {
    sel.removeAllRanges();
    sel.addRange(ranges[safeIdx].cloneRange());
  } catch {
    // ignore detached ranges
  }
}

export function scrollChatFindMatchIntoView(
  scrollEl: HTMLElement | null,
  range: Range | undefined,
  topInsetPx = 0,
): void {
  if (!scrollEl || !range) return;
  const rect = range.getBoundingClientRect();
  if (rect.width === 0 && rect.height === 0) return;
  const rootRect = scrollEl.getBoundingClientRect();
  const visibleHeight = Math.max(40, rootRect.height - topInsetPx);
  const targetTop =
    scrollEl.scrollTop + (rect.top - rootRect.top) - topInsetPx - visibleHeight * 0.38;
  scrollEl.scrollTo({
    top: Math.max(0, targetTop),
    behavior: "smooth",
  });
}
