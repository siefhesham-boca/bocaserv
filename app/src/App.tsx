import { ReactNode, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import logo from "./logo.svg";
import { api } from "./api";
import { BoxIcon, GearIcon, GlobeIcon, GridIcon, PulseIcon, QueueIcon, RackIcon, AutopilotIcon, PlugIcon } from "./icons";
import Overview from "./pages/Overview";
import Sites from "./pages/Sites";
import Services from "./pages/Services";
import Versions from "./pages/Versions";
import Settings from "./pages/Settings";
import About from "./pages/About";
import Monitor from "./pages/Monitor";
import Queues from "./pages/Queues";
import Autopilot from "./pages/Autopilot";
import Mcp from "./pages/Mcp";

export type PageKey = "overview" | "services" | "sites" | "versions" | "queues" | "autopilot" | "mcp" | "monitor" | "settings" | "about";
const NAV: { key: PageKey; label: string; icon: ReactNode }[] = [
  { key: "overview", label: "Overview", icon: <GridIcon /> },
  { key: "services", label: "Services", icon: <RackIcon /> },
  { key: "sites", label: "Sites", icon: <GlobeIcon /> },
  { key: "versions", label: "PHP & Node", icon: <BoxIcon /> },
  { key: "queues", label: "Queues", icon: <QueueIcon /> },
  { key: "autopilot", label: "Autopilot", icon: <AutopilotIcon /> },
  { key: "mcp", label: "MCP servers", icon: <PlugIcon /> },
  { key: "monitor", label: "Monitor", icon: <PulseIcon /> },
  { key: "settings", label: "Settings", icon: <GearIcon /> },
];

function App() {
  const [page, setPage] = useState<PageKey>("overview");
  // Bumped when something changes outside the window (menu-bar Start/Stop everything) so pages reload.
  const [tick, setTick] = useState(0);
  const [sites, setSites] = useState<number | null>(null);

  // Help → About BocaServ in the menu bar.
  useEffect(() => {
    const off = listen("open-about", () => setPage("about"));
    return () => void off.then((f) => f());
  }, []);
  useEffect(() => {
    const off = listen<string | null>("state-changed", (e) => {
      setTick((t) => t + 1);
      if (e.payload) alert(e.payload);
    });
    return () => void off.then((f) => f());
  }, []);
  // Also reload when the window comes back into view and every 15 s while it's visible: tools installed from the
  // terminal and services that stop on their own then show up without a restart.
  useEffect(() => {
    const bump = () => document.visibilityState === "visible" && setTick((t) => t + 1);
    const timer = setInterval(bump, 15000);
    window.addEventListener("focus", bump);
    return () => (clearInterval(timer), window.removeEventListener("focus", bump));
  }, []);
  useEffect(() => {
    api.sitesList().then((s) => setSites(s.length), () => {});
  }, [page, tick]);

  return (
    <div className="shell">
      <div className="drag" data-tauri-drag-region />
      <nav className="sidebar" aria-label="Main">
        <div className="brand">
          <img src={logo} alt="" />
          BocaServ
        </div>
        {NAV.map((n) => (
          <button key={n.key} className="nav" aria-current={page === n.key ? "page" : undefined} onClick={() => setPage(n.key)}>
            {n.icon}
            {n.label}
            {n.key === "sites" && sites != null && <span className="count">{sites}</span>}
          </button>
        ))}
        <div className="foot">
          <button className="link quiet" onClick={() => setPage("about")}>
            About BocaServ
          </button>
        </div>
      </nav>
      <main>
        {page === "overview" && <Overview tick={tick} go={setPage} />}
        {page === "services" && <Services tick={tick} go={setPage} />}
        {page === "sites" && <Sites tick={tick} />}
        {page === "versions" && <Versions />}
        {page === "queues" && <Queues key={tick} />}
        {page === "autopilot" && <Autopilot />}
        {page === "mcp" && <Mcp />}
        {page === "monitor" && <Monitor />}
        {page === "settings" && <Settings />}
        {page === "about" && <About />}
      </main>
    </div>
  );
}

export default App;
