import "@fontsource-variable/nunito";
import { getCurrentWindow } from "@tauri-apps/api/window";
import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { LimitPopup } from "./alerts/LimitPopup";
import { ToastView } from "./alerts/ToastView";
import { MotionRoot } from "./components/MotionRoot";
import "./styles/tokens.css";

// Every window loads this page; the window's label says what it shows.
const label = getCurrentWindow().label;
const view = label === "toast" ? <ToastView /> : label === "limit-popup" ? <LimitPopup /> : <App />;
if (label === "toast" || label === "limit-popup") {
  // Alert windows are transparent around their card.
  document.documentElement.dataset.alert = "";
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <MotionRoot>{view}</MotionRoot>
  </React.StrictMode>,
);
