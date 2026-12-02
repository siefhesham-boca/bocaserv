import React from "react";
import ReactDOM from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import App from "./App";
import TrayPanel from "./TrayPanel";
import "./styles.css";

// The same page serves the main window and the menu-bar panel (window "tray").
const tray = getCurrentWindow().label === "tray";
if (tray) document.documentElement.classList.add("is-tray");

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(<React.StrictMode>{tray ? <TrayPanel /> : <App />}</React.StrictMode>);
