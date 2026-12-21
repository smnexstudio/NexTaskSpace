import "@fontsource-variable/geist";
import "@fontsource-variable/geist-mono";
import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/components.css";
import "./styles/layout.css";
import "./styles/calendar.css";
import "./styles/reports.css";

import { QueryClientProvider } from "@tanstack/react-query";
import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { CaptureApp } from "./capture/CaptureApp";
import { NoteWindowApp } from "./notes/NoteWindowApp";
import { TitleBar } from "./components/TitleBar";
import { queryClient } from "./store/queries";

const params = new URLSearchParams(window.location.search);
const isCapture = params.get("window") === "capture";
const noteId = params.get("window") === "note" ? params.get("id") : null;
if (isCapture) document.documentElement.classList.add("capture-window");
if (noteId) document.documentElement.classList.add("note-window");
// The main window draws its own title bar (the Windows one is off).
const main = !isCapture && !noteId;
if (main) document.documentElement.classList.add("has-titlebar");

const root = document.getElementById("root");
if (root) {
  ReactDOM.createRoot(root).render(
    <React.StrictMode>
      <QueryClientProvider client={queryClient}>
        {noteId ? (
          <NoteWindowApp id={noteId} />
        ) : isCapture ? (
          <CaptureApp />
        ) : (
          <>
            <TitleBar />
            <div className="win-body">
              <App />
            </div>
          </>
        )}
      </QueryClientProvider>
    </React.StrictMode>,
  );
}
