import "@fontsource-variable/nunito";
import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { MotionRoot } from "./components/MotionRoot";
import "./styles/tokens.css";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <MotionRoot>
      <App />
    </MotionRoot>
  </React.StrictMode>,
);
