import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, Tool, TOOL_NAMES } from "./api";
import { Action, Modal, useLoad } from "./ui";

/** Pick a version of `tool` and install it. MySQL instead asks for the archive downloaded from its site. */
export function InstallModal({ tool, installed, action, onClose, onDone }: { tool: Tool; installed: string[]; action: Action; onClose: () => void; onDone: () => void }) {
  const name = TOOL_NAMES[tool];
  const { data: versions, error } = useLoad(async () => (tool === "mysql" ? [] : (await api.toolsAvailable(tool)).reverse()), [tool]);
  const [pick, setPick] = useState<string>("");
  const choice = pick || versions?.find((v) => !installed.includes(v)) || "";

  const install = () => {
    onClose();
    action.run(tool, `Installing ${name} ${choice}…${tool === "redis" ? " (built on this Mac, about a minute)" : ""}`, async () => {
      await api.toolInstall(tool, choice);
      onDone();
    });
  };
  const fromFile = async () => {
    const file = await open({ filters: [{ name: "MySQL archive (.tar.gz)", extensions: ["gz"] }] });
    if (typeof file !== "string") return;
    onClose();
    action.run(tool, "Installing MySQL…", async () => (await api.toolInstallFile(tool, file), onDone()));
  };

  if (tool === "mysql")
    return (
      <Modal
        title="Install MySQL"
        onClose={onClose}
        footer={
          <>
            <button className="btn" onClick={() => openUrl("https://dev.mysql.com/downloads/mysql/")}>
              Open mysql.com
            </button>
            <button className="btn primary" onClick={fromFile}>
              Choose the downloaded file…
            </button>
          </>
        }
      >
        <p className="muted">
          MySQL’s site only lets browsers download it. On mysql.com pick your system and download the archive (macOS: “Compressed TAR Archive”, ARM 64-bit on Apple Silicon; Linux: the generic glibc “.tar.xz”; Windows: “ZIP Archive”), then choose that file here.
        </p>
      </Modal>
    );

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
