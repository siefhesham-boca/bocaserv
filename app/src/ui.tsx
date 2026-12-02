import { ReactNode, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

/** Load data with an error state; `reload` re-runs it. `deps` re-run it too (e.g. a refresh counter). */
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

/** Run one action at a time: `busy` names it (and which item it is for), errors land in `error`. */
export function useAction() {
  const [busy, setBusy] = useState<{ key: string; label: string } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const run = async (key: string, label: string, fn: () => Promise<unknown>) => {
    setBusy({ key, label });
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

export function Page({ title, subtitle, actions, children }: { title: string; subtitle?: ReactNode; actions?: ReactNode; children: ReactNode }) {
  return (
    <section className="page">
      <header className="page-head">
        <div>
          <h1>{title}</h1>
          {subtitle && <p>{subtitle}</p>}
        </div>
        <div className="row">{actions}</div>
      </header>
      {children}
    </section>
  );
}

type Progress = { file: string; done: number; total: number | null };
const mb = (n: number) => `${(n / 1048576).toFixed(n < 10485760 ? 1 : 0)} MB`;

/** Bottom-centered status for the current action (with a download bar while it downloads), or its error. */
export function Toast({ action }: { action: Action }) {
  const [progress, setProgress] = useState<Progress | null>(null);
  const busy = action.busy != null;
  useEffect(() => {
    setProgress(null);
    if (!busy) return;
    const off = listen<[string, number, number | null]>("download-progress", ({ payload: [file, done, total] }) => setProgress({ file, done, total }));
    return () => void off.then((f) => f());
  }, [busy]);

  if (action.busy) {
    const pct = progress?.total ? Math.min(100, Math.round((progress.done / progress.total) * 100)) : null;
    return (
      <div className="toast" role="status">
        <span className="spinner" aria-hidden />
        <div className="stack grow">
          <span>{action.busy.label}</span>
          {progress && (
            <>
              <div className="progress" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct ?? undefined}>
                <div style={{ width: pct == null ? "100%" : `${pct}%` }} className={pct == null ? "indeterminate" : undefined} />
              </div>
              <span className="muted small">
                {progress.file} · {mb(progress.done)}
                {progress.total ? ` of ${mb(progress.total)} (${pct}%)` : ""}
              </span>
            </>
          )}
        </div>
      </div>
    );
  }
  if (action.error)
    return (
      <div className="toast error" role="alert">
        <span className="grow">{action.error}</span>
        <button className="btn sm" onClick={action.clearError}>
          Dismiss
        </button>
      </div>
    );
  return null;
}

export function Tile({ text, color, small }: { text: string; color: string; small?: boolean }) {
  return (
    <span className={`tile${small ? " sm" : ""}`} style={{ background: color }} aria-hidden>
      {text}
    </span>
  );
}

export function StatusPill({ on, busy, onText = "Running", offText = "Stopped" }: { on: boolean; busy?: boolean; onText?: string; offText?: string }) {
  return (
    <span className={`pill${busy ? " busy" : on ? " on" : ""}`}>
      <span className="dot" aria-hidden />
      {busy ? "Working…" : on ? onText : offText}
    </span>
  );
}

/** "⋯" button with a small dropdown menu. Closes on outside click and Escape. */
export function Menu({ label, items }: { label: string; items: ({ label: string; danger?: boolean; onSelect: () => void } | "divider")[] }) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent | KeyboardEvent) => {
      if (e instanceof KeyboardEvent ? e.key === "Escape" : !ref.current?.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener("mousedown", close);
    document.addEventListener("keydown", close);
    return () => {
      document.removeEventListener("mousedown", close);
      document.removeEventListener("keydown", close);
    };
  }, [open]);
  return (
    <div className="menu-wrap" ref={ref}>
      <button className="btn ghost icon" aria-label={label} aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}>
        ⋯
      </button>
      {open && (
        <div className="menu" role="menu">
          {items.map((it, i) =>
            it === "divider" ? (
              <hr key={i} />
            ) : (
              <button key={it.label} role="menuitem" className={it.danger ? "danger" : ""} onClick={() => (setOpen(false), it.onSelect())}>
                {it.label}
              </button>
            ),
          )}
        </div>
      )}
    </div>
  );
}

export function Modal({ title, onClose, children, footer }: { title: string; onClose: () => void; children: ReactNode; footer?: ReactNode }) {
  // Closing: React removes the window at once, so leave a static copy that fades out, whatever closed it.
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const node = ref.current;
    return () => {
      if (!node || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
      const ghost = node.cloneNode(true) as HTMLElement;
      ghost.classList.add("closing");
      ghost.setAttribute("aria-hidden", "true");
      document.body.appendChild(ghost);
      setTimeout(() => ghost.remove(), 170);
    };
  }, []);
  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [onClose]);
  return (
    <div ref={ref} className="overlay" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="modal" role="dialog" aria-modal="true" aria-label={title}>
        <h2>{title}</h2>
        {children}
        <div className="modal-foot">{footer ?? <button className="btn" onClick={onClose}>Close</button>}</div>
      </div>
    </div>
  );
}
