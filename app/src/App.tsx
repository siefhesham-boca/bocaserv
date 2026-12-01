import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

type Platform = { os: "macos" | "linux" | "windows"; arch: string };

function App() {
  const [platform, setPlatform] = useState<Platform | null>(null);

  useEffect(() => {
    invoke<Platform>("platform").then(setPlatform);
  }, []);

  return (
    <main style={{ fontFamily: "system-ui, sans-serif", padding: 32 }}>
      <h1>BocaServ</h1>
      <p>{platform ? `Running on ${platform.os} (${platform.arch})` : "Detecting platform…"}</p>
    </main>
  );
}

export default App;
