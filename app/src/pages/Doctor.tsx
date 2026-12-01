import { useState } from "react";
import { api } from "../api";
import { Notice, Page, useAction, useLoad } from "../ui";

export default function Doctor() {
  const { data: checks, error, reload } = useLoad(api.doctorChecks);
  const action = useAction();
  const [log, setLog] = useState<string[]>([]);
  const fixable = checks?.some((c) => !c.ok && c.fix && c.fix.kind !== "manual");
  const missing = checks?.filter((c) => !c.ok && c.required).length ?? 0;

  const fixAll = () =>
    action.run("Installing what is missing… (you may be asked for your password)", async () => {
      setLog(await api.doctorFix());
      reload();
    });

  return (
    <Page
      title="Doctor"
      actions={
        <>
          <button onClick={reload} disabled={!!action.busy}>
            Check again
          </button>
          <button className="primary" onClick={fixAll} disabled={!fixable || !!action.busy}>
            Fix all
          </button>
        </>
      }
    >
      <p className="lead">
        {checks == null
          ? "Checking your system…"
          : missing === 0
            ? "Everything BocaServ needs is in place."
            : `${missing} required item${missing > 1 ? "s" : ""} missing. "Fix all" installs them and asks for your password once if needed.`}
      </p>
      <Notice error={error ?? action.error} busy={action.busy} />
      <ul className="checks">
        {checks?.map((c) => (
          <li key={c.name} className={c.ok ? "ok" : c.required ? "bad" : "warn"}>
            <span className="mark" aria-label={c.ok ? "ok" : "missing"}>
              {c.ok ? "✓" : c.required ? "✕" : "!"}
            </span>
            <div>
              <strong>{c.name}</strong>
              <div className="muted">{c.detail}</div>
              {!c.ok && c.fix?.kind === "manual" && <div className="hint">{c.fix.arg}</div>}
            </div>
          </li>
        ))}
      </ul>
      {log.length > 0 && (
        <pre className="log" aria-label="Fix results">
          {log.join("\n")}
        </pre>
      )}
    </Page>
  );
}
