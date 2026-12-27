import "@/public/index.css";
import * as Tooltip from "@radix-ui/react-tooltip";
import { StrictMode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { ToastProvider } from "@/client/components/Toast";
import { DensityProvider } from "@/client/contexts/DensityContext";
import { ThemeProvider } from "@/client/contexts/ThemeContext";
import type { OnboardingStep } from "@/desktop/bindings.gen";
import { App } from "./App";
import { BackendProvider } from "./lib/backend";
import "./lib/i18n";

async function start() {
  // Outside the app (a browser during development) the Rust side is played by a mock.
  if (
    process.env.NODE_ENV !== "production" &&
    !("__TAURI_INTERNALS__" in window)
  ) {
    const { installMock } = await import("./lib/mock");
    // `#tryReading` opens on that step, and `#error` with something that went wrong.
    const hash = location.hash.slice(1);
    if (hash === "error") {
      const error = { code: "engine_failed", params: {} };
      installMock("finished", { code: "speech_failed", error });
    } else {
      installMock((hash as OnboardingStep) || undefined);
    }
  }
  const element = document.getElementById("root");
  if (!element) throw new Error("the page has no root element");
  // Kept across a hot reload: a second root on the same element would remount everything. Bun needs
  // `import.meta.hot.data` spelled out. It drops what is written there from the build that ships, so
  // the root is never read back from it.
  const root: Root = import.meta.hot.data.root ?? createRoot(element);
  import.meta.hot.data.root = root;
  root.render(
    <StrictMode>
      <ThemeProvider>
        <DensityProvider>
          <Tooltip.Provider>
            <ToastProvider>
              <BackendProvider>
                <App />
              </BackendProvider>
            </ToastProvider>
          </Tooltip.Provider>
        </DensityProvider>
      </ThemeProvider>
    </StrictMode>,
  );
}

void start();
