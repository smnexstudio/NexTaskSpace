// An optional passphrase for an export, typed twice so a slip can't lock the
// file with something nobody knows. The export is an AES-256 zip.
export const MIN_PASSPHRASE = 8;

/** What is wrong with the two entries, or null when they are fine (or empty: no passphrase). */
export function passphraseProblem(pass: string, repeat: string): string | null {
  if (!pass) return null;
  if (Array.from(pass).length < MIN_PASSPHRASE) return `Use at least ${MIN_PASSPHRASE} characters`;
  if (pass !== repeat) return "The two passphrases don't match";
  return null;
}

export function PassphraseFields({
  id,
  pass,
  repeat,
  onPass,
  onRepeat,
}: {
  id: string;
  pass: string;
  repeat: string;
  onPass: (v: string) => void;
  onRepeat: (v: string) => void;
}) {
  const problem = pass ? passphraseProblem(pass, repeat) : null;
  return (
    <div className="passphrase">
      <div style={{ display: "grid", gap: 8, gridTemplateColumns: "minmax(0, 1fr) minmax(0, 1fr)" }}>
        <input
          id={`${id}-pass`}
          type="password"
          className="input"
          aria-label="Passphrase"
          placeholder="Passphrase"
          autoComplete="new-password"
          spellCheck={false}
          value={pass}
          onChange={(e) => onPass(e.target.value)}
        />
        <input
          id={`${id}-repeat`}
          type="password"
          className="input"
          aria-label="Repeat the passphrase"
          placeholder="Repeat it"
          autoComplete="new-password"
          spellCheck={false}
          value={repeat}
          onChange={(e) => onRepeat(e.target.value)}
        />
      </div>
      {problem ? (
        <div className="row-hint" role="alert" style={{ color: "var(--bad, #c0392b)" }}>
          {problem}
        </div>
      ) : (
        <div className="row-hint">
          Optional. Locks the file as a zip that opens with this passphrase in 7-Zip or WinZip, not Windows&apos; Extract
          all. A long passphrase is safest, and if it is lost the file can&apos;t be opened.
        </div>
      )}
    </div>
  );
}
