// First run: ask for the details the app would otherwise have to guess.
// Nothing here is read from Windows or sent anywhere; it is saved in the
// local database and can be changed later in Settings.
import { useState } from "react";
import type { Settings } from "../bindings/Settings";
import type { Theme } from "../bindings/Theme";
import { useUpdateSettings } from "../store/queries";

const THEMES: { id: Theme; label: string }[] = [
  { id: "system", label: "System" },
  { id: "light", label: "Light" },
  { id: "dark", label: "Dark" },
];

function errorText(e: unknown): string | null {
  if (!e) return null;
  if (typeof e === "object" && "message" in e) return String((e as { message: unknown }).message);
  return String(e);
}

export function WelcomeScreen({ settings }: { settings: Settings }) {
  const update = useUpdateSettings();
  const [name, setName] = useState(settings.display_name);
  const [cap, setCap] = useState(String(settings.active_project_cap));
  const [wip, setWip] = useState(String(settings.wip_limit));
  const [hours, setHours] = useState(String(settings.daily_capacity_minutes / 60));
  const [touched, setTouched] = useState(false);

  const nameOk = name.trim().length > 0;
  const capN = Number(cap);
  const wipN = Number(wip);
  const hoursN = Number(hours);
  const numbersOk =
    Number.isInteger(capN) && capN >= 1 && capN <= 20 &&
    Number.isInteger(wipN) && wipN >= 1 && wipN <= 20 &&
    hoursN >= 0.5 && hoursN <= 16;

  return (
    <main className="welcome" id="main">
      <form
        className="card welcome-card"
        aria-labelledby="welcome-title"
        noValidate
        onSubmit={(e) => {
          e.preventDefault();
          setTouched(true);
          if (!nameOk || !numbersOk) return;
          update.mutate({
            display_name: name.trim(),
            active_project_cap: capN,
            wip_limit: wipN,
            daily_capacity_minutes: Math.round(hoursN * 60),
            onboarded: true,
          });
        }}
      >
        <div className="welcome-head">
          <span className="brand-mark" aria-hidden="true">
            N
          </span>
          <div>
            <h1 id="welcome-title" className="welcome-title">
              Welcome to NexTaskSpace
            </h1>
            <p className="muted">
              A few details to set up your workspace. Everything stays on this computer, and you
              can change any of it later in Settings.
            </p>
          </div>
        </div>

        <div className="field">
          <label className="field-label" htmlFor="welcome-name">
            Your name
          </label>
          <input
            id="welcome-name"
            className="input"
            value={name}
            maxLength={60}
            autoFocus
            autoComplete="off"
            aria-invalid={touched && !nameOk}
            aria-describedby={touched && !nameOk ? "welcome-name-error" : undefined}
            onChange={(e) => setName(e.target.value)}
          />
          {touched && !nameOk && (
            <div id="welcome-name-error" className="field-error">
              Enter the name to show on your comments and in the sidebar.
            </div>
          )}
        </div>

        <div className="field">
          <div className="field-label" id="welcome-theme">
            Theme
          </div>
          <div className="seg" role="group" aria-labelledby="welcome-theme">
            {THEMES.map((t) => (
              <button
                key={t.id}
                type="button"
                className={settings.theme === t.id ? "on" : ""}
                aria-pressed={settings.theme === t.id}
                onClick={() => update.mutate({ theme: t.id })}
              >
                {t.label}
              </button>
            ))}
          </div>
        </div>

        <fieldset className="welcome-limits">
          <legend className="field-label">Focus limits</legend>
          <p className="row-hint">
            These keep your workload small on purpose. The defaults suit most people.
          </p>
          <div className="welcome-grid">
            <div className="field">
              <label className="field-label" htmlFor="welcome-cap">
                Active projects at once
              </label>
              <input
                id="welcome-cap"
                className="input"
                type="number"
                min={1}
                max={20}
                value={cap}
                onChange={(e) => setCap(e.target.value)}
              />
              <div className="row-hint">New projects past this start paused.</div>
            </div>
            <div className="field">
              <label className="field-label" htmlFor="welcome-wip">
                Tasks in progress at once
              </label>
              <input
                id="welcome-wip"
                className="input"
                type="number"
                min={1}
                max={20}
                value={wip}
                onChange={(e) => setWip(e.target.value)}
              />
              <div className="row-hint">Going over asks you first.</div>
            </div>
            <div className="field">
              <label className="field-label" htmlFor="welcome-hours">
                Hours of work per day
              </label>
              <input
                id="welcome-hours"
                className="input"
                type="number"
                min={0.5}
                max={16}
                step={0.5}
                value={hours}
                onChange={(e) => setHours(e.target.value)}
              />
              <div className="row-hint">Today warns when you plan more.</div>
            </div>
          </div>
          {touched && !numbersOk && (
            <div className="field-error">
              Use 1 to 20 projects, 1 to 20 tasks and 0.5 to 16 hours.
            </div>
          )}
        </fieldset>

        {errorText(update.error) && (
          <div className="field-error" role="alert">
            {errorText(update.error)}
          </div>
        )}

        <div className="welcome-actions">
          <button type="submit" className="btn btn-primary" disabled={update.isPending}>
            Get started
          </button>
        </div>
      </form>
    </main>
  );
}
