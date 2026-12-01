import { useState } from "react";
import logo from "./logo.svg";
import Doctor from "./pages/Doctor";
import Tools from "./pages/Tools";
import Sites from "./pages/Sites";
import Settings from "./pages/Settings";

const PAGES = { sites: "Sites", tools: "Tools", doctor: "Doctor", settings: "Settings" } as const;
type PageKey = keyof typeof PAGES;

function App() {
  const [page, setPage] = useState<PageKey>("doctor");
  return (
    <div className="shell">
      <nav className="sidebar" aria-label="Main">
        <div className="brand">
          <img className="logo" src={logo} alt="" />
          BocaServ
        </div>
        {(Object.keys(PAGES) as PageKey[]).map((key) => (
          <button key={key} className={page === key ? "active" : ""} aria-current={page === key ? "page" : undefined} onClick={() => setPage(key)}>
            {PAGES[key]}
          </button>
        ))}
      </nav>
      <main>
        {page === "doctor" && <Doctor />}
        {page === "tools" && <Tools />}
        {page === "sites" && <Sites />}
        {page === "settings" && <Settings />}
      </main>
    </div>
  );
}

export default App;
