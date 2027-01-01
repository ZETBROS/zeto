import { createRoot } from "react-dom/client";
import "./styles/tokens.css";
import "./styles/app.css";
import "./styles/appearance.css";
import { applyAppearanceToRoot, loadAppearance } from "./lib/appearance";
import { initDesktopBridge } from "./lib/desktop-bridge";
import { WidgetErrorBoundary } from "./components/WidgetErrorBoundary";
import { initGlobalCrashReporter } from "./lib/crashReporter";
import { App } from "./App";

applyAppearanceToRoot(loadAppearance());
initDesktopBridge();
initGlobalCrashReporter();
document.addEventListener("contextmenu", (event) => {
  const target = event.target as HTMLElement | null;
  if (
    target &&
    (target.tagName === "INPUT" ||
      target.tagName === "TEXTAREA" ||
      target.isContentEditable ||
      Boolean(target.closest("input, textarea, [contenteditable='true']")))
  ) {
    return;
  }
  event.preventDefault();
});
createRoot(document.getElementById("root")!).render(
  <WidgetErrorBoundary fullScreen label="app">
    <App />
  </WidgetErrorBoundary>,
);
