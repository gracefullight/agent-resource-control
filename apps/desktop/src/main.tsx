import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { syncTrayLabels } from "@/bridge/tray-labels-client";
import { DesktopApplication } from "@/desktop-application";
import { initializeLocale } from "@/locale/active-locale";
import "@/desktop-theme.css";

// NFR-020: resolve the locale from the WebView's languages before the first
// render, then give the native tray the resolved catalog's labels once. A
// failed call leaves the tray in English.
initializeLocale();
void syncTrayLabels();

const container = document.getElementById("root");
if (!container) throw new Error("ARC desktop root is missing");
createRoot(container).render(
  <StrictMode>
    <DesktopApplication />
  </StrictMode>,
);
