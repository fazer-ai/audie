import { expect, test } from "bun:test";
import * as Tooltip from "@radix-ui/react-tooltip";
import { fireEvent, render, screen } from "@testing-library/react";
import { ToastProvider } from "@/client/components/Toast";
import { DensityProvider } from "@/client/contexts/DensityContext";
import { ThemeProvider } from "@/client/contexts/ThemeContext";
import { App } from "@/desktop/App";
import { BackendProvider } from "@/desktop/lib/backend";
import { installMock } from "@/desktop/lib/mock";

async function open(highlightProblem: string | null, page: string) {
  installMock("finished", null, highlightProblem);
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
  fireEvent.click(await screen.findByRole("button", { name: page }));
}
const bar = () =>
  screen.findByRole("switch", {
    name: "Show floating bar",
  });

test("where no window goes over the apps, the bar is off and nobody is sent to it", async () => {
  await open("no_overlay_window", "General");
  const shown = (await bar()) as HTMLButtonElement;
  expect(shown.disabled).toBe(true);
  expect(shown.getAttribute("aria-checked")).toBe("false");
  expect(screen.queryByRole("radio", { name: "Bottom right" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Reading" }));
  await screen.findByText(/can't highlight words in other apps/);
});

test("the bar stays where only the highlight does not work", async () => {
  await open("no_accessibility", "General");
  expect(((await bar()) as HTMLButtonElement).disabled).toBe(false);
  screen.getByRole("radio", { name: "Bottom right" });
  fireEvent.click(screen.getByRole("button", { name: "Reading" }));
  await screen.findByText(/Follow the text in the audie bar/);
});
