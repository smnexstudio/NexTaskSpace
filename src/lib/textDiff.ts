// Plain-text lines of a TipTap document and a line diff, for the
// side-by-side "View changes" of a description.

type Node = { type?: string; text?: string; content?: Node[]; attrs?: Record<string, unknown> };

const BLOCKS = new Set(["paragraph", "heading", "codeBlock", "blockquote", "horizontalRule", "image"]);

function inline(n: Node): string {
  if (n.type === "text") return n.text ?? "";
  if (n.type === "hardBreak") return " ";
  if (n.type === "mention") return `@${String(n.attrs?.label ?? n.attrs?.id ?? "")}`;
  return (n.content ?? []).map(inline).join("");
}

/** One line per block; list items keep a bullet or checkbox mark. */
export function docLines(json: string | null): string[] {
  if (!json) return [];
  let doc: Node;
  try {
    doc = JSON.parse(json) as Node;
  } catch {
    return [json];
  }
  const out: string[] = [];
  const walk = (n: Node, prefix: string) => {
    if (n.type === "taskItem") {
      const mark = n.attrs?.checked ? "[x] " : "[ ] ";
      (n.content ?? []).forEach((c, i) => walk(c, i === 0 ? prefix + mark : prefix + "    "));
      return;
    }
    if (n.type === "listItem") {
      (n.content ?? []).forEach((c, i) => walk(c, i === 0 ? prefix + "• " : prefix + "  "));
      return;
    }
    if (n.type === "horizontalRule") {
      out.push(prefix + "———");
      return;
    }
    if (n.type === "image") {
      out.push(prefix + "[image]");
      return;
    }
    if (n.type && BLOCKS.has(n.type)) {
      if (n.type === "blockquote") {
        (n.content ?? []).forEach((c) => walk(c, prefix + "> "));
        return;
      }
      const hashes = n.type === "heading" ? "#".repeat(Number(n.attrs?.level ?? 1)) + " " : "";
      out.push(prefix + hashes + inline(n));
      return;
    }
    if (n.type === "table") {
      for (const row of n.content ?? []) out.push(prefix + (row.content ?? []).map(inline).join(" | "));
      return;
    }
    (n.content ?? []).forEach((c) => walk(c, prefix));
  };
  walk(doc, "");
  return out;
}

export type DiffRow = { left: string | null; right: string | null; kind: "same" | "changed" | "removed" | "added" };

/** Line diff (longest common subsequence) laid out as side-by-side rows. */
export function sideBySide(a: string[], b: string[]): DiffRow[] {
  const n = a.length;
  const m = b.length;
  const lcs: number[][] = Array.from({ length: n + 1 }, () => new Array<number>(m + 1).fill(0));
  for (let i = n - 1; i >= 0; i--)
    for (let j = m - 1; j >= 0; j--) lcs[i][j] = a[i] === b[j] ? lcs[i + 1][j + 1] + 1 : Math.max(lcs[i + 1][j], lcs[i][j + 1]);
  const rows: DiffRow[] = [];
  let removed: string[] = [];
  let added: string[] = [];
  const flush = () => {
    const k = Math.max(removed.length, added.length);
    for (let x = 0; x < k; x++) {
      const l = removed[x] ?? null;
      const r = added[x] ?? null;
      rows.push({ left: l, right: r, kind: l !== null && r !== null ? "changed" : l !== null ? "removed" : "added" });
    }
    removed = [];
    added = [];
  };
  let i = 0;
  let j = 0;
  while (i < n || j < m) {
    if (i < n && j < m && a[i] === b[j]) {
      flush();
      rows.push({ left: a[i], right: b[j], kind: "same" });
      i++;
      j++;
    } else if (j < m && (i === n || lcs[i][j + 1] >= lcs[i + 1][j])) {
      added.push(b[j++]);
    } else {
      removed.push(a[i++]);
    }
  }
  flush();
  return rows;
}

export type WordPart = { kind: "same" | "del" | "ins"; text: string };

/** Word diff of two texts (whitespace kept with the words), for a comment
 *  edit shown inline. Very long texts come back as one removed and one
 *  added part. */
export function wordDiff(a: string, b: string): WordPart[] {
  const x = a.split(/(\s+)/).filter((t) => t !== "");
  const y = b.split(/(\s+)/).filter((t) => t !== "");
  if (x.length * y.length > 4_000_000) {
    return [
      ...(a ? [{ kind: "del" as const, text: a }] : []),
      ...(b ? [{ kind: "ins" as const, text: b }] : []),
    ];
  }
  const n = x.length;
  const m = y.length;
  const lcs: number[][] = Array.from({ length: n + 1 }, () => new Array<number>(m + 1).fill(0));
  for (let i = n - 1; i >= 0; i--)
    for (let j = m - 1; j >= 0; j--) lcs[i][j] = x[i] === y[j] ? lcs[i + 1][j + 1] + 1 : Math.max(lcs[i + 1][j], lcs[i][j + 1]);
  const out: WordPart[] = [];
  const push = (kind: WordPart["kind"], text: string) => {
    const last = out[out.length - 1];
    if (last?.kind === kind) last.text += text;
    else out.push({ kind, text });
  };
  let i = 0;
  let j = 0;
  while (i < n || j < m) {
    if (i < n && j < m && x[i] === y[j]) {
      push("same", x[i]);
      i++;
      j++;
    } else if (i < n && (j === m || lcs[i + 1][j] >= lcs[i][j + 1])) {
      push("del", x[i++]);
    } else {
      push("ins", y[j++]);
    }
  }
  return out;
}

/** Unified line diff: changed lines with up to `context` unchanged lines
 *  around them; longer unchanged stretches become one "gap" row. */
export type LineRow = { kind: "same" | "del" | "ins" | "gap"; text: string };

export function unifiedLines(a: string[], b: string[], context = 1): LineRow[] {
  const rows: LineRow[] = [];
  let dels: LineRow[] = [];
  let inss: LineRow[] = [];
  const flush = () => {
    // Within each changed run: removed lines first, then added.
    rows.push(...dels, ...inss);
    dels = [];
    inss = [];
  };
  for (const r of sideBySide(a, b)) {
    if (r.kind === "same") {
      flush();
      rows.push({ kind: "same", text: r.left ?? "" });
    } else {
      if (r.left !== null) dels.push({ kind: "del", text: r.left });
      if (r.right !== null) inss.push({ kind: "ins", text: r.right });
    }
  }
  flush();
  const near = rows.map((_, i) => rows.slice(Math.max(0, i - context), i + context + 1).some((r) => r.kind !== "same"));
  const out: LineRow[] = [];
  rows.forEach((r, i) => {
    if (r.kind !== "same" || near[i]) out.push(r);
    else if (out[out.length - 1]?.kind !== "gap") out.push({ kind: "gap", text: "" });
  });
  return out;
}
