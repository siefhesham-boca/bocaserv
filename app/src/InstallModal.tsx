import { useState } from "react";
import { api, SERVICES, Tool, TOOL_NAMES } from "./api";
import { Action, Modal, useLoad } from "./ui";

/** Pick a version of `tool` and install it. */
export function InstallModal({ tool, installed, action, onClose, onDone }: { tool: Tool; installed: string[]; action: Action; onClose: () => void; onDone: () => void }) {
  const name = TOOL_NAMES[tool];
  const { data: versions, error } = useLoad(async () => (await api.toolsAvailable(tool)).reverse(), [tool]);
  const [pick, setPick] = useState<string>("");
  const choice = pick || versions?.find((v) => !installed.includes(v)) || "";

  const install = () => {
    onClose();
    action.run(tool, `Installing ${name} ${choice}…${tool === "redis" ? " (may take a minute)" : ""}`, async () => {
      await api.toolInstall(tool, choice);
      // One click installs and switches on: a service starts right away.
      if (SERVICES.includes(tool)) await api.serviceStart(tool);
      onDone();
    });
  };
  return (
    <Modal
      title={`Install ${name}`}
      onClose={onClose}
      footer={
        <>
          <button className="btn" onClick={onClose}>
            Cancel
          </button>
          <button className="btn primary" disabled={!choice || installed.includes(choice)} onClick={install}>
            Install {name} {choice}
          </button>
        </>
      }
    >
      {error && <p className="muted">{error}</p>}
      {versions == null && !error && (
        <p className="row muted">
          <span className="spinner" aria-hidden /> Looking up available versions…
        </p>
      )}
      {versions && (
        <label className="stack">
          <span className="muted">Version (newest first)</span>
          <select value={choice} onChange={(e) => setPick(e.target.value)}>
            {versions.map((v) => (
              <option key={v} disabled={installed.includes(v)}>
                {v}
                {installed.includes(v) ? " (installed)" : ""}
              </option>
            ))}
          </select>
        </label>
      )}
    </Modal>
  );
}
