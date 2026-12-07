import { MotionConfig } from "motion/react";
import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { spring } from "./lib/motion";
import "./styles/tokens.css";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    {/* reducedMotion="user": honours the OS "reduce motion" setting by skipping
        transform/layout animations app-wide. */}
    <MotionConfig transition={spring} reducedMotion="user">
      <App />
    </MotionConfig>
  </React.StrictMode>,
);
