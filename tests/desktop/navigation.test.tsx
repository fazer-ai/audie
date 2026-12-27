import { expect, test } from "bun:test";
import * as Tooltip from "@radix-ui/react-tooltip";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { ToastProvider } from "@/client/components/Toast";
import { DensityProvider } from "@/client/contexts/DensityContext";
import { ThemeProvider } from "@/client/contexts/ThemeContext";
import { App } from "@/desktop/App";
import { BackendProvider } from "@/desktop/lib/backend";
import { installMock } from "@/desktop/lib/mock";

function open() {
  installMock();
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
}
const goTo = async (name: string) =>
  fireEvent.click(
    within(await screen.findByRole("navigation")).getByRole("button", { name }),
  );
const page = (name: string) => screen.findByRole("heading", { level: 1, name });
const button = (name: string) =>
  screen.getByRole<HTMLButtonElement>("button", { name });

test("back and forward go through the sections, and a new one drops what was ahead", async () => {
  open();
  await page("Reading");
  expect(button("Back").disabled).toBe(true);
  await goTo("Dictation");
  await goTo("General");
  fireEvent.click(button("Back"));
  await page("Dictation");
  // The keys of a Mac, which is what the mock plays.
  fireEvent.keyDown(window, { code: "BracketLeft", metaKey: true });
  await page("Reading");
  fireEvent.keyDown(window, { code: "BracketRight", metaKey: true });
  await page("Dictation");
  await goTo("About");
  expect(button("Forward").disabled).toBe(true);
});

test("the bar can go to a corner, and be left out", async () => {
  open();
  await goTo("General");
  fireEvent.click(await screen.findByRole("radio", { name: "Top left" }));
  const corner = await screen.findByRole<HTMLInputElement>("radio", {
    name: "Top left",
  });
  expect(corner.checked).toBe(true);
  fireEvent.click(
    screen.getByRole("switch", { name: "Show a bar over the other apps" }),
  );
  await page("General");
  expect(screen.queryByRole("radio", { name: "Top left" })).toBeNull();
});
