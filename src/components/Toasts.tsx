import { useToasts } from "../store/toast";
import { Icon } from "./Icon";

/** The single toast, at the bottom centre of the content column. */
export function Toasts() {
  const { toast: t, dismiss, pause, resume } = useToasts();
  return (
    <div className="toasts" role="status" aria-live="polite">
      {t && (
        <div
          key={t.id}
          className={t.kind === "error" ? "toast toast-error" : "toast"}
          role={t.kind === "error" ? "alert" : undefined}
          onMouseEnter={pause}
          onMouseLeave={resume}
          onFocus={pause}
          onBlur={resume}
        >
          <span className="toast-text">
            {t.text}
            {t.detail && <span className="toast-detail">{t.detail}</span>}
          </span>
          {t.actions?.map((a) => (
            <button
              key={a.label}
              type="button"
              className="toast-action"
              onClick={() => {
                dismiss(t.id);
                a.run();
              }}
            >
              {a.label}
            </button>
          ))}
          <button type="button" className="toast-close" aria-label="Dismiss" onClick={() => dismiss(t.id)}>
            <Icon name="close" small />
          </button>
        </div>
      )}
    </div>
  );
}
