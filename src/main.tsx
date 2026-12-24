import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { SuiteErrorBoundary } from "@keep-suite/ui";
import "./styles/app.css";
import { App } from "./App";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <SuiteErrorBoundary appName="知脉">
      <App />
    </SuiteErrorBoundary>
  </StrictMode>,
);
