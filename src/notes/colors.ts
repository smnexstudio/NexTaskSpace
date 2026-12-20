// Sticky-note colours: pastel presets, and inks that stay readable on any
// colour picked with "+".
export const NOTE_COLORS = ["#FBF0B8", "#D9F0DF", "#D9E8FA", "#F8DDE3", "#E6DEF7"] as const;

function rgb(hex: string): [number, number, number] {
  const n = parseInt(hex.slice(1), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

/** Relative luminance (WCAG). */
export function luminance(hex: string): number {
  const [r, g, b] = rgb(/^#[0-9a-fA-F]{6}$/.test(hex) ? hex : "#FBF0B8").map((v) => {
    const c = v / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** CSS variables for a note: background, a darker top bar and border, and ink. */
export function noteVars(color: string): React.CSSProperties {
  const dark = luminance(color) < 0.3;
  return {
    "--note-bg": color,
    "--note-top": `color-mix(in srgb, ${color} 88%, ${dark ? "white" : "black"})`,
    "--note-border": `color-mix(in srgb, ${color} 72%, ${dark ? "white" : "black"})`,
    "--note-ink": dark ? "#FAFAFA" : "#18181B",
    "--note-muted": dark ? "rgba(250,250,250,.72)" : "#52525B",
  } as React.CSSProperties;
}
