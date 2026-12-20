// The main window's title bar (design: NexTaskSpace title bar). Drawn by the
// app in place of the Windows bar: 40 px, the app's colours, drag to move,
// double-click to maximize, and the snap layouts menu on hovering Maximize.
import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

/** "NexTaskSpace (NexTaskSpace-demo)" → the folder name shown as a chip. */
export function workspaceOf(title: string | null | undefined): string | null {
  const m = /^NexTaskSpace \((.+)\)$/.exec(title ?? "");
  return m ? m[1] : null;
}

/** Hovering Maximize this long opens Windows' snap layouts, as on the system bar. */
const SNAP_DELAY = 600;

export function TitleBar() {
  const [maximized, setMaximized] = useState(false);
  const [workspace, setWorkspace] = useState<string | null>(null);
  const snapTimer = useRef<number | undefined>(undefined);

  useEffect(() => {
    const win = getCurrentWindow();
    let unlisten: (() => void) | undefined;
    let gone = false;
    const sync = () =>
      void win
        .isMaximized()
        .then((m) => !gone && setMaximized(!!m))
        .catch(() => {});
    sync();
    void win
      .title()
      .then((t) => !gone && setWorkspace(workspaceOf(t)))
      .catch(() => {});
    win
      .onResized(sync)
      .then((u) => (gone ? u() : (unlisten = u)))
      .catch(() => {});
    return () => {
      gone = true;
      unlisten?.();
      window.clearTimeout(snapTimer.current);
    };
  }, []);

  const win = () => getCurrentWindow();
  const stopSnap = () => window.clearTimeout(snapTimer.current);

  return (
    <header className="titlebar" data-tauri-drag-region>
      <span className="titlebar-mark" aria-hidden="true" data-tauri-drag-region>
        N
      </span>
      <span className="titlebar-title" data-tauri-drag-region>
        NexTaskSpace
      </span>
      {workspace && (
        <span className="titlebar-chip" data-tauri-drag-region title={`Data folder: ${workspace}`}>
          {workspace}
        </span>
      )}
      <span className="titlebar-fill" data-tauri-drag-region />
      <button type="button" className="titlebar-btn" aria-label="Minimize" title="Minimize" onClick={() => void win().minimize()}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
          <path d="M0 5h10" stroke="currentColor" strokeWidth="1" />
        </svg>
      </button>
      <button
        type="button"
        className="titlebar-btn"
        aria-label={maximized ? "Restore" : "Maximize"}
        title={maximized ? "Restore" : "Maximize"}
        onClick={() => {
          stopSnap();
          void win().toggleMaximize();
        }}
        onMouseEnter={() => {
          stopSnap();
          // Only for this window: the keys go to whichever window has focus.
          if (!document.hasFocus()) return;
          snapTimer.current = window.setTimeout(() => void invoke("show_snap_layouts").catch(() => {}), SNAP_DELAY);
        }}
        onMouseLeave={stopSnap}
      >
        {maximized ? (
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
            <path d="M2.5 2.5V.5h7v7h-2M.5 2.5h7v7h-7z" fill="none" stroke="currentColor" strokeWidth="1" />
          </svg>
        ) : (
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
            <rect x=".5" y=".5" width="9" height="9" fill="none" stroke="currentColor" strokeWidth="1" />
          </svg>
        )}
      </button>
      <button type="button" className="titlebar-btn titlebar-close" aria-label="Close" title="Close" onClick={() => void win().close()}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
          <path d="M.5.5l9 9M9.5.5l-9 9" stroke="currentColor" strokeWidth="1" />
        </svg>
      </button>
    </header>
  );
}
