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

test("the line about audie Pro signs the address up right there", async () => {
  installMock();
  const internals = (window as unknown as { __TAURI_INTERNALS__: Internals })
    .__TAURI_INTERNALS__;
  const sent: unknown[] = [];
  const { invoke } = internals;
  internals.invoke = (command, ...rest) => {
    if (command === "waitlist_join") sent.push(rest[0]);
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
  fireEvent.click(await screen.findByRole("button", { name: "Notify me" }));
  const email = await screen.findByLabelText("Your email");
  fireEvent.change(email, { target: { value: "ana@example.com" } });
  fireEvent.click(screen.getByRole("button", { name: "Notify me" }));
  await screen.findByText("Done. We'll email you when Pro is out.");
  expect(sent).toEqual([{ email: "ana@example.com", locale: "en" }]);
});
