import { expect, test } from "bun:test";
import * as Tooltip from "@radix-ui/react-tooltip";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { ToastProvider } from "@/client/components/Toast";
import { DensityProvider } from "@/client/contexts/DensityContext";
import { ThemeProvider } from "@/client/contexts/ThemeContext";
import { App } from "@/desktop/App";
import type { OnboardingStep } from "@/desktop/bindings.gen";
import { BackendProvider } from "@/desktop/lib/backend";
import { errorText } from "@/desktop/lib/errors";
import { installMock } from "@/desktop/lib/mock";
import { isWorthReporting } from "@/desktop/lib/report";

interface Internals {
  invoke: (command: string, ...rest: unknown[]) => Promise<unknown>;
}

// What the window asks Rust for, by name.
function open(step: OnboardingStep, isIntelOnApple = true) {
  installMock(step, null, null, isIntelOnApple);
  const internals = (window as unknown as { __TAURI_INTERNALS__: Internals })
    .__TAURI_INTERNALS__;
  const asked: string[] = [];
  const { invoke } = internals;
  internals.invoke = (command, ...rest) => {
    asked.push(command);
    return invoke(command, ...rest);
  };
  render(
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
    </ThemeProvider>,
  );
  return asked;
}
const press = async (name: string) =>
  fireEvent.click(await screen.findByRole("button", { name }));
const title = (name: string) =>
  screen.findByRole("heading", { level: 1, name });
const WARNING = "This Mac needs another version of audie";

test("the right version comes before the first steps, and the button leads to it", async () => {
  const asked = open("welcome");
  await title(WARNING);
  await press("Download the right version");
  await waitFor(() => expect(asked).toContain("intel_change"));
  expect(asked).not.toContain("intel_keep");
});

test("who goes on finds the app where it was, and Rust knows it", async () => {
  const asked = open("finished");
  await title(WARNING);
  await press("Continue anyway");
  await title("Reading");
  expect(asked).toContain("intel_keep");
});

test("nobody else sees the warning", async () => {
  open("welcome", false);
  await title("What do you want to do with audie?");
});

test("dictation asks for the right version instead of blaming the processor", () => {
  const error = { code: "intel_on_apple", params: {} };
  expect(errorText(error)).toContain("version of audie for Apple chips");
  expect(isWorthReporting(error)).toBe(false);
});
