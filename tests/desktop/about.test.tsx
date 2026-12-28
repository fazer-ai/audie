import { expect, test } from "bun:test";
import * as Tooltip from "@radix-ui/react-tooltip";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { ToastProvider } from "@/client/components/Toast";
import { DensityProvider } from "@/client/contexts/DensityContext";
import { ThemeProvider } from "@/client/contexts/ThemeContext";
import { App } from "@/desktop/App";
import { BackendProvider } from "@/desktop/lib/backend";
import { installMock } from "@/desktop/lib/mock";

interface Internals {
  invoke: (command: string, ...rest: unknown[]) => Promise<unknown>;
}

test("the line about audie Pro opens the page of the waitlist", async () => {
  installMock();
  const internals = (window as unknown as { __TAURI_INTERNALS__: Internals })
    .__TAURI_INTERNALS__;
  const pages: unknown[] = [];
  const { invoke } = internals;
  internals.invoke = (command, ...rest) => {
    if (command === "page_open") pages.push(rest[0]);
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
  const sections = await screen.findByRole("navigation", { name: "Sections" });
  fireEvent.click(within(sections).getByText("About"));
  const hint = await screen.findByText(/The audie you use today stays free/);
  // The nearest box around the line that has a button is the line itself.
  let line = hint.parentElement;
  while (line && !within(line).queryByRole("button")) line = line.parentElement;
  fireEvent.click(within(line as HTMLElement).getByRole("button"));
  expect(pages).toEqual([{ page: "waitlist" }]);
});
