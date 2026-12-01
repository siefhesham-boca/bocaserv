import { ReactNode, useEffect, useState } from "react";
import logo from "./logo.svg";
import { api } from "./api";
import { BoxIcon, GearIcon, GlobeIcon, PulseIcon, RackIcon } from "./icons";
import Overview from "./pages/Overview";
import Sites from "./pages/Sites";
import Tools from "./pages/Tools";
import Doctor from "./pages/Doctor";
import Settings from "./pages/Settings";

type PageKey = "overview" | "sites" | "tools" | "doctor" | "settings";
const NAV: { key: PageKey; label: string; icon: ReactNode }[] = [
  { key: "overview", label: "Overview", icon: <RackIcon /> },
  { key: "sites", label: "Sites", icon: <GlobeIcon /> },
  { key: "tools", label: "Tools", icon: <BoxIcon /> },
  { key: "doctor", label: "Doctor", icon: <PulseIcon /> },
  { key: "settings", label: "Settings", icon: <GearIcon /> },
];

function App() {
  const [page, setPage] = useState<PageKey>("overview");
  const [missing, setMissing] = useState(0);
  const [siteCount, setSiteCount] = useState<number | null>(null);

  // Sidebar hints: required Doctor items missing, number of sites. Refreshed when the page changes.
  useEffect(() => {
    api.doctorChecks().then((c) => setMissing(c.filter((x) => !x.ok && x.required).length), () => {});
    api.sitesList().then((s) => setSiteCount(s.length), () => {});
  }, [page]);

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
            {n.key === "sites" && siteCount != null && <span className="badge">{siteCount}</span>}
            {n.key === "doctor" && missing > 0 && <span className="alert" aria-label={`${missing} missing`} />}
          </button>
        ))}
      </nav>
      <main>
        {page === "overview" && <Overview onOpen={setPage} />}
        {page === "sites" && <Sites />}
        {page === "tools" && <Tools />}
        {page === "doctor" && <Doctor />}
        {page === "settings" && <Settings />}
      </main>
    </div>
  );
}

export default App;
