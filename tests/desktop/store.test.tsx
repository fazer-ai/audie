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
  expect(
    screen.queryByRole("button", { name: "Check for updates" }),
  ).toBeNull();
  expect(
    screen.queryByRole("switch", { name: "Check for updates daily" }),
  ).toBeNull();
});

test("the other copies still look for new versions", async () => {
  installMock("finished", null, null, false, "closed");
  await open("About");
  await screen.findByRole("button", { name: "Check for updates" });
  screen.getByRole("switch", { name: "Check for updates daily" });
  expect(screen.queryByText("The Microsoft Store updates audie.")).toBeNull();
});

test("turned off in Windows, opening at login has no switch until the person undoes it there", async () => {
  const windows = { fromStore: true, loginBlocked: true };
  installMock("finished", null, null, false, "closed", windows);
  await open("General");
  await screen.findByRole("button", { name: "Open Windows settings" });
  expect(
    screen.queryByRole("switch", {
      name: "Open at startup",
    }),
  ).toBeNull();

  windows.loginBlocked = false;
  fireEvent.focus(window);
  await screen.findByRole("switch", {
    name: "Open at startup",
  });
});

test("the copy of the Store says that the microphone is off only after a No", async () => {
  for (const [microphone, hint] of [
    ["notAsked", "Lets audie hear what you dictate."],
    [
      "denied",
      "Microphone access is off. Allow audie to use it in Windows settings.",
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

test("reading the screen asks for a permission only on the Mac", async () => {
  installMock("finished", null, null, false, "closed");
  await open("Reading");
  await screen.findByText("Screen Recording");
  cleanup();
  installMock("finished", null, null, false, "closed", { fromStore: true });
  await open("Reading");
  await screen.findByRole("heading", { level: 1, name: "Reading" });
  expect(screen.queryByText("Screen Recording")).toBeNull();
});
