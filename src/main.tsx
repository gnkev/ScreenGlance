import "@fontsource-variable/nunito";
import { getCurrentWindow } from "@tauri-apps/api/window";
import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { LimitPopup } from "./alerts/LimitPopup";
import { ToastView } from "./alerts/ToastView";
import { MotionRoot } from "./components/MotionRoot";
import { Widget } from "./widget/Widget";
import "./styles/tokens.css";

// Every window loads this page; the window's label says what it shows.
const label = getCurrentWindow().label;
const VIEWS: Record<string, () => React.ReactNode> = {
  toast: () => <ToastView />,
  "limit-popup": () => <LimitPopup />,
  widget: () => <Widget />,
};
const view = VIEWS[label]?.() ?? <App />;
if (label in VIEWS) {
  // Alert and widget windows are transparent around their card.
  document.documentElement.dataset.transparent = "";
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <MotionRoot>{view}</MotionRoot>
  </React.StrictMode>,
);
