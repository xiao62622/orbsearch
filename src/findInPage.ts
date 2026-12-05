const MATCH_HIGHLIGHT = "orbsearch-find-match";
const CURRENT_HIGHLIGHT = "orbsearch-find-current";

const BLOCK_SELECTOR = [
  "p",
  "h1",
  "h2",
  "h3",
  "h4",
  "li",
  "blockquote",
  "pre",
  "article",
  "header",
  "td",
  "th",
].join(",");

const EXCLUDED_SELECTOR = [
  "button",
  "input",
  "select",
  "textarea",
  "script",
  "style",
  "noscript",
  "[aria-hidden='true']",
  "[hidden]",
].join(",");

interface TextSegment {
  node: Text;
  start: number;
  end: number;
  block: Element;
}

interface HighlightRegistryLike {
  set(name: string, highlight: unknown): void;
  delete(name: string): boolean;
}

interface HighlightConstructor {
  new (...ranges: Range[]): unknown;
}

function highlightApi():
  | { Highlight: HighlightConstructor; registry: HighlightRegistryLike }
  | null {
  const scope = globalThis as typeof globalThis & {
    CSS?: { highlights?: HighlightRegistryLike };
    Highlight?: HighlightConstructor;
  };
  if (!scope.CSS?.highlights || !scope.Highlight) {
    return null;
  }
  return {
    Highlight: scope.Highlight,
    registry: scope.CSS.highlights,
  };
}

function locateOffset(
  segments: TextSegment[],
  offset: number,
): { node: Text; offset: number } | null {
  for (const segment of segments) {
    if (offset <= segment.end) {
      return {
        node: segment.node,
        offset: Math.max(0, Math.min(offset - segment.start, segment.node.length)),
      };
    }
  }
  return null;
}

export function findTextRanges(root: HTMLElement, query: string): Range[] {
  if (!query) {
    return [];
  }

  const segments: TextSegment[] = [];
  let combinedText = "";
  let previousBlock: Element | null = null;
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
    acceptNode(node) {
      const parent = node.parentElement;
      if (!parent || parent.closest(EXCLUDED_SELECTOR)) {
        return NodeFilter.FILTER_REJECT;
      }
      return NodeFilter.FILTER_ACCEPT;
    },
  });

  let current = walker.nextNode();
  while (current) {
    const node = current as Text;
    const block = node.parentElement?.closest(BLOCK_SELECTOR) ?? root;
    if (previousBlock && block !== previousBlock) {
      combinedText += "\n";
    }

    const start = combinedText.length;
    combinedText += node.data;
    segments.push({
      node,
      start,
      end: combinedText.length,
      block,
    });
    previousBlock = block;
    current = walker.nextNode();
  }

  if (!combinedText || segments.length === 0) {
    return [];
  }

  const escapedQuery = query.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const matcher = new RegExp(escapedQuery, "giu");
  const ranges: Range[] = [];

  for (const match of combinedText.matchAll(matcher)) {
    const start = match.index;
    const end = start + match[0].length;
    const startPosition = locateOffset(segments, start);
    const endPosition = locateOffset(segments, end);
    if (!startPosition || !endPosition) {
      continue;
    }

    const range = document.createRange();
    range.setStart(startPosition.node, startPosition.offset);
    range.setEnd(endPosition.node, endPosition.offset);
    ranges.push(range);
  }

  return ranges;
}

export function clearFindHighlights(): void {
  const api = highlightApi();
  if (!api) {
    return;
  }
  api.registry.delete(MATCH_HIGHLIGHT);
  api.registry.delete(CURRENT_HIGHLIGHT);
}

export function applyFindHighlights(
  ranges: Range[],
  activeMatch: number,
): void {
  clearFindHighlights();
  const api = highlightApi();
  if (!api || ranges.length === 0) {
    return;
  }

  try {
    const current = ranges[activeMatch];
    if (current) {
      api.registry.set(
        CURRENT_HIGHLIGHT,
        new api.Highlight(current),
      );
    }

    const otherMatches = ranges.filter((_, index) => index !== activeMatch);
    if (otherMatches.length > 0) {
      api.registry.set(
        MATCH_HIGHLIGHT,
        new api.Highlight(...otherMatches),
      );
    }
  } catch {
    // Older webviews may expose a partial Highlight API.
    clearFindHighlights();
  }
}

export function revealFindRange(
  range: Range,
  scrollContainer: HTMLElement,
): void {
  if (typeof range.getBoundingClientRect !== "function") {
    return;
  }
  const rect = range.getBoundingClientRect();
  if (rect.width === 0 && rect.height === 0) {
    return;
  }

  const containerRect = scrollContainer.getBoundingClientRect();
  const topBoundary = containerRect.top + 24;
  const bottomBoundary = containerRect.bottom - 24;
  if (rect.top >= topBoundary && rect.bottom <= bottomBoundary) {
    return;
  }

  const centeredTop =
    scrollContainer.scrollTop +
    rect.top -
    containerRect.top -
    scrollContainer.clientHeight / 2 +
    rect.height / 2;
  scrollContainer.scrollTop = Math.max(0, centeredTop);
}
