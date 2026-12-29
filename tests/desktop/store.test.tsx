import { afterEach, expect, test } from "bun:test";
import * as Tooltip from "@radix-ui/react-tooltip";
import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from "@testing-library/react";
import { ToastProvider } from "@/client/components/Toast";
import { DensityProvider } from "@/client/contexts/DensityContext";
import { ThemeProvider } from "@/client/contexts/ThemeContext";
import { App } from "@/desktop/App";
import { BackendProvider } from "@/desktop/lib/backend";
import { installMock } from "@/desktop/lib/mock";

afterEach(cleanup);

function show() {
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

async function open(section: string) {
  show();
  const sections = await screen.findByRole("navigation", { name: "Sections" });
  fireEvent.click(within(sections).getByText(section));
}

test("the copy of the Store has nothing to update itself with", async () => {
  installMock("finished", null, null, false, "closed", { fromStore: true });
  await open("About");
  await screen.findByText("The Microsoft Store updates audie.");
  expect(screen.queryByRole("button", { name: "Check now" })).toBeNull();
  expect(
    screen.queryByRole("switch", { name: "Look for new versions" }),
  ).toBeNull();
});

test("the other copies still look for new versions", async () => {
  installMock("finished", null, null, false, "closed");
  await open("About");
  await screen.findByRole("button", { name: "Check now" });
  screen.getByRole("switch", { name: "Look for new versions" });
  expect(screen.queryByText("The Microsoft Store updates audie.")).toBeNull();
});

test("turned off in Windows, opening at login has no switch until the person undoes it there", async () => {
  const windows = { fromStore: true, loginBlocked: true };
  installMock("finished", null, null, false, "closed", windows);
  await open("General");
  await screen.findByRole("button", { name: "Open settings" });
  expect(screen.queryByRole("switch", { name: "Open at login" })).toBeNull();

  windows.loginBlocked = false;
  fireEvent.focus(window);
  await screen.findByRole("switch", { name: "Open at login" });
});

test("the copy of the Store says that the microphone is off only after a No", async () => {
  for (const [microphone, hint] of [
    ["notAsked", "To hear what you dictate."],
    [
      "denied",
      "To hear what you dictate. It is off: turn it on for audie in the settings of Windows.",
    ],
  ] as const) {
    const store = { fromStore: true, microphone };
    installMock("permissions", null, null, false, "closed", store);
    show();
    await screen.findByText(hint);
    expect(screen.queryByText(/desktop apps/)).toBeNull();
    cleanup();
  }
});
