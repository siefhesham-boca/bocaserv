import { useState } from "react";
import { api } from "../api";
import { Page, Toast, useAction, useLoad } from "../ui";

export default function Doctor() {
  const { data: checks, error, reload } = useLoad(api.doctorChecks);
  const action = useAction();
  const [log, setLog] = useState<string[]>([]);
  const fixable = checks?.some((c) => !c.ok && c.fix && c.fix.kind !== "manual");
  const missing = checks?.filter((c) => !c.ok && c.required).length ?? 0;

  const fixAll = () =>
    action.run("Fixing… macOS may ask for your password once", async () => {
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
            Fix everything
          </button>
        </>
      }
    >
      <p className="lead">
        {checks == null
          ? "Checking this Mac…"
          : missing === 0
            ? "Everything BocaServ needs is in place."
            : `${missing} thing${missing > 1 ? "s" : ""} to set up. “Fix everything” installs them and asks for your password once if needed.`}
      </p>
      <div className="group">
        {checks?.map((c) => {
          const kind = c.ok ? "ok" : c.required ? "bad" : "warn";
          return (
            <div className="item" key={c.name}>
              <span className={`status ${kind}`} aria-label={c.ok ? "OK" : c.required ? "Missing" : "Optional"}>
                {c.ok ? "✓" : c.required ? "✕" : "!"}
              </span>
              <div className="grow">
                <div className="title">{c.name}</div>
                <div className="sub">{c.detail}</div>
                {!c.ok && c.fix?.kind === "manual" && <div className="sub">{c.fix.arg}</div>}
              </div>
            </div>
          );
        })}
      </div>
      {log.length > 0 && <pre className="log">{log.join("\n")}</pre>}
      <Toast busy={action.busy} error={error ?? action.error} onClose={action.clearError} />
    </Page>
  );
}
