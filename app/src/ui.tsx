import { ReactNode, useCallback, useEffect, useState } from "react";

/** Load data with an error state; `reload` re-runs it. */
export function useLoad<T>(fn: () => Promise<T>, deps: unknown[] = []) {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<string | null>(null);
  const reload = useCallback(() => {
    setError(null);
    fn().then(setData, (e) => setError(String(e)));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, deps);
  useEffect(reload, [reload]);
  return { data, error, reload };
}

/** Run one action at a time, with a busy label and an error. */
export function useAction() {
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const run = async (label: string, fn: () => Promise<unknown>) => {
    setBusy(label);
    setError(null);
    try {
      await fn();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  };
  return { busy, error, run, clearError: () => setError(null) };
}
export type Action = ReturnType<typeof useAction>;

export function Page({ title, actions, children }: { title: string; actions?: ReactNode; children: ReactNode }) {
  return (
    <section className="page">
      <header className="page-head">
        <h1>{title}</h1>
        <div className="row">{actions}</div>
      </header>
      {children}
    </section>
  );
}

/** Floating status: never shifts the layout under the pointer. */
export function Toast({ busy, error, onClose }: { busy?: string | null; error?: string | null; onClose?: () => void }) {
  if (busy)
    return (
      <div className="toast" role="status">
        <span className="spinner" aria-hidden /> {busy}
      </div>
    );
  if (error)
    return (
      <div className="toast error" role="alert">
        {error}
        {onClose && (
          <button className="plain" onClick={onClose} aria-label="Dismiss">
            ✕
          </button>
        )}
      </div>
    );
  return null;
}

export function Switch({ on, label, disabled, onChange }: { on: boolean; label: string; disabled?: boolean; onChange: (v: boolean) => void }) {
  return <button className="switch" role="switch" aria-checked={on} aria-label={label} disabled={disabled} onClick={() => onChange(!on)} />;
}

export function Led({ on, busy }: { on: boolean; busy?: boolean }) {
  return <span className={`led${busy ? " busy" : on ? " on" : ""}`} aria-hidden />;
}
