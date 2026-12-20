// jsdom has no layout. ProseMirror asks for rectangles when scrolling the
// selection into view; give it empty ones.
const empty = () => ({ x: 0, y: 0, top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0, toJSON: () => ({}) });
const rects = () => Object.assign([], { item: () => null }) as unknown as DOMRectList;
for (const proto of [Range.prototype, Element.prototype, Text.prototype as unknown as Element]) {
  const p = proto as unknown as Record<string, unknown>;
  if (!("getClientRects" in p) || typeof p.getClientRects !== "function") p.getClientRects = rects;
  if (!("getBoundingClientRect" in p) || typeof p.getBoundingClientRect !== "function")
    p.getBoundingClientRect = empty;
}
if (!document.elementFromPoint) document.elementFromPoint = () => null;
