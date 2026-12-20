// Applies the theme setting: "system" follows Windows, and changes there
// apply live. The resolved theme goes on <html data-theme> for the CSS, and
// to the native window so its title bar matches.
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect } from "react";
import type { Theme } from "../bindings/Theme";

const query = () => window.matchMedia?.("(prefers-color-scheme: dark)");

export function resolveTheme(theme: Theme, systemDark: boolean): "light" | "dark" {
  if (theme === "system") return systemDark ? "dark" : "light";
  return theme;
}

function apply(theme: Theme) {
  const resolved = resolveTheme(theme, query()?.matches ?? false);
  document.documentElement.dataset.theme = resolved;
  try {
    void getCurrentWindow()
      .setTheme(theme === "system" ? null : theme)
      .catch(() => {});
  } catch {
    // Not running inside Tauri (tests, plain browser).
  }
}

export function useApplyTheme(theme: Theme | undefined) {
  useEffect(() => {
    if (!theme) return;
    apply(theme);
    if (theme !== "system") return;
    const mq = query();
    if (!mq) return;
    const onChange = () => apply(theme);
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, [theme]);
}
