import "@/public/index.css";
import * as Tooltip from "@radix-ui/react-tooltip";
import { StrictMode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { ToastProvider } from "@/client/components/Toast";
import { DensityProvider } from "@/client/contexts/DensityContext";
import { ThemeProvider } from "@/client/contexts/ThemeContext";
import type { OnboardingStep, ProCard } from "@/desktop/bindings.gen";
import { App } from "./App";
import { BackendProvider } from "./lib/backend";
import "./lib/i18n";

async function start() {
  // Outside the app (a browser during development) the Rust side is played by a mock.
  if (
    process.env.NODE_ENV !== "production" &&
    !("__TAURI_INTERNALS__" in window)
  ) {
    const { installMock, PRO_CARD } = await import("./lib/mock");
    // `#tryReading` opens on that step, `#error` with something that went wrong (`#error=offline` with
    // that code) `#intel` as the version for Intel on an Apple chip and `#store` as
    // the one of the Microsoft Store (`#store=blocked` when it was told in Windows not to open at login, and
    // `#store=notAsked` and `#store=denied` in the first steps, about the microphone). `#ubuntu` is
    // Ubuntu, and `#ubuntu=missing` after asking for an image there without its
    // model (`#ubuntu=refused` and `#ubuntu=shared` after refusing to let the screen be seen).
    const hash = location.hash.slice(1);
    const [kind, code = "engine_failed"] = hash.split("=");
    if (kind === "error") {
      const error = { code, params: {} };
      installMock("finished", { code: "speech_failed", error });
    } else if (kind === "intel") {
      installMock("welcome", null, null, true);
    } else if (kind === "ubuntu") {
      const notices: Record<string, [string, string]> = {
        missing: ["picture_model_missing", "picture_model_missing"],
        refused: ["speech_failed", "screen_refused"],
        shared: ["speech_failed", "screen_refused_shared"],
      };
      const found = notices[code];
      const notice = found
        ? { code: found[0], error: { code: found[1], params: {} } }
        : null;
      const ubuntu = { isUbuntu: true };
      installMock("finished", notice, null, false, "closed", ubuntu);
    } else if (kind === "store") {
      const microphone =
        code === "notAsked" || code === "denied" ? code : undefined;
      const step = microphone ? "permissions" : "finished";
      installMock(step, null, null, false, "closed", {
        microphone,
        fromStore: true,
        loginBlocked: code === "blocked",
      });
    } else {
      const proCard = sessionStorage.getItem(PRO_CARD) as ProCard | null;
      installMock(
        (hash as OnboardingStep) || undefined,
        null,
        null,
        false,
        proCard ?? undefined,
      );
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
