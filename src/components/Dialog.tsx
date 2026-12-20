// Modal dialog and a promise-based confirm dialog.
import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { create } from "zustand";

type ModalProps = {
  title: string;
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
  width?: number;
  /** Where the dialog sits: centred, or near the top like a command palette. */
  placement?: "center" | "top";
  labelledBy?: string;
  /** Extra class on the dialog box, for dialogs with their own layout. */
  className?: string;
};

const FOCUSABLE = 'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

export function Modal({ title, onClose, children, footer, width = 520, placement = "center", className }: ModalProps) {
  const ref = useRef<HTMLDivElement>(null);
  const returnTo = useRef<Element | null>(null);

  useEffect(() => {
    returnTo.current = document.activeElement;
    const el = ref.current;
    const first = el?.querySelector<HTMLElement>("[data-autofocus]") ?? el?.querySelector<HTMLElement>(FOCUSABLE);
    first?.focus();
    return () => {
      if (returnTo.current instanceof HTMLElement) returnTo.current.focus();
    };
  }, []);

  function onKeyDown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.stopPropagation();
      onClose();
      return;
    }
    if (e.key !== "Tab" || !ref.current) return;
    // Keep focus inside the dialog.
    const items = Array.from(ref.current.querySelectorAll<HTMLElement>(FOCUSABLE));
    if (items.length === 0) return;
    const first = items[0];
    const last = items[items.length - 1];
    if (e.shiftKey && document.activeElement === first) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault();
      first.focus();
    }
  }

  return (
    <div className={placement === "top" ? "overlay overlay-top" : "overlay"} onMouseDown={onClose}>
      <div
        ref={ref}
        className={className ? `modal ${className}` : "modal"}
        role="dialog"
        aria-modal="true"
        aria-label={title}
        style={{ width }}
        onMouseDown={(e) => e.stopPropagation()}
        onKeyDown={onKeyDown}
      >
        {children}
        {footer && <div className="modal-foot">{footer}</div>}
      </div>
    </div>
  );
}

// ---- confirm ----

type ConfirmRequest = {
  title: string;
  body: ReactNode;
  confirmLabel: string;
  danger?: boolean;
  resolve: (ok: boolean) => void;
};

const useConfirmStore = create<{ req: ConfirmRequest | null }>(() => ({ req: null }));

/** Shows a confirm dialog and resolves to true when the person confirms. */
export function confirmDialog(opts: Omit<ConfirmRequest, "resolve">): Promise<boolean> {
  return new Promise((resolve) => {
    useConfirmStore.setState({ req: { ...opts, resolve } });
  });
}

export function ConfirmHost() {
  const req = useConfirmStore((s) => s.req);
  const choice = useChoiceStore((s) => s.req);
  if (choice) return <ChoiceDialog req={choice} />;
  if (!req) return null;
  const done = (ok: boolean) => {
    useConfirmStore.setState({ req: null });
    req.resolve(ok);
  };
  return (
    <Modal
      title={req.title}
      onClose={() => done(false)}
      width={440}
      footer={
        <>
          <button type="button" className="btn btn-sm" onClick={() => done(false)}>
            Cancel
          </button>
          <button
            type="button"
            className={req.danger ? "btn btn-sm btn-danger" : "btn btn-sm btn-primary"}
            data-autofocus
            onClick={() => done(true)}
          >
            {req.confirmLabel}
          </button>
        </>
      }
    >
      <div className="modal-body">
        <h2 className="modal-title">{req.title}</h2>
        <div className="muted" style={{ fontSize: 13, lineHeight: 1.5 }}>
          {req.body}
        </div>
      </div>
    </Modal>
  );
}

// ---- choice: more than two answers ----

export type Choice<T extends string> = { value: T; label: string; kind?: "primary" | "danger" | "plain" };

type ChoiceRequest = {
  title: string;
  body: ReactNode;
  choices: Choice<string>[];
  resolve: (value: string | null) => void;
};

const useChoiceStore = create<{ req: ChoiceRequest | null }>(() => ({ req: null }));

/** Asks a question with several answers; resolves to null when dismissed. */
export function choiceDialog<T extends string>(opts: { title: string; body: ReactNode; choices: Choice<T>[] }): Promise<T | null> {
  return new Promise((resolve) => {
    useChoiceStore.setState({ req: { ...opts, resolve: resolve as (v: string | null) => void } });
  });
}

function ChoiceDialog({ req }: { req: ChoiceRequest }) {
  const done = (v: string | null) => {
    useChoiceStore.setState({ req: null });
    req.resolve(v);
  };
  const cls = { primary: "btn btn-sm btn-primary", danger: "btn btn-sm btn-danger", plain: "btn btn-sm" };
  return (
    <Modal
      title={req.title}
      onClose={() => done(null)}
      width={440}
      footer={
        <>
          {req.choices.map((c) => (
            <button
              key={c.value}
              type="button"
              className={cls[c.kind ?? "plain"]}
              data-autofocus={c.kind === "primary" ? true : undefined}
              onClick={() => done(c.value)}
            >
              {c.label}
            </button>
          ))}
        </>
      }
    >
      <div className="modal-body">
        <h2 className="modal-title">{req.title}</h2>
        <div className="muted" style={{ fontSize: 13, lineHeight: 1.5 }}>
          {req.body}
        </div>
      </div>
    </Modal>
  );
}

// ---- prompt ----

type PromptRequest = {
  title: string;
  label: string;
  confirmLabel: string;
  initial?: string;
  maxLength?: number;
  /** Lets the person confirm with the box empty, which resolves to "". */
  optional?: boolean;
  resolve: (value: string | null) => void;
};

const usePromptStore = create<{ req: PromptRequest | null }>(() => ({ req: null }));

/** Asks for one line of text; resolves to null when cancelled. */
export function promptDialog(opts: Omit<PromptRequest, "resolve">): Promise<string | null> {
  return new Promise((resolve) => {
    usePromptStore.setState({ req: { ...opts, resolve } });
  });
}

export function PromptHost() {
  const req = usePromptStore((s) => s.req);
  if (!req) return null;
  return <PromptForm key={req.title} req={req} />;
}

function PromptForm({ req }: { req: PromptRequest }) {
  const [value, setValue] = useState(req.initial ?? "");
  const done = (v: string | null) => {
    usePromptStore.setState({ req: null });
    req.resolve(v);
  };
  return (
    <Modal title={req.title} onClose={() => done(null)} width={420}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          if (value.trim() || req.optional) done(value.trim());
        }}
      >
        <div className="modal-body">
          <h2 className="modal-title">{req.title}</h2>
          <div className="field">
            <label className="field-label" htmlFor="prompt-input">
              {req.label}
            </label>
            <input
              id="prompt-input"
              className="input"
              value={value}
              maxLength={req.maxLength ?? 80}
              data-autofocus
              onChange={(e) => setValue(e.target.value)}
            />
          </div>
        </div>
        <div className="modal-foot">
          <button type="button" className="btn btn-sm" onClick={() => done(null)}>
            Cancel
          </button>
          <button type="submit" className="btn btn-sm btn-primary" disabled={!value.trim() && !req.optional}>
            {req.confirmLabel}
          </button>
        </div>
      </form>
    </Modal>
  );
}
