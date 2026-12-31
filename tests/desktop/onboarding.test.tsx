import { expect, spyOn, test } from "bun:test";
import * as Tooltip from "@radix-ui/react-tooltip";
import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { ToastProvider } from "@/client/components/Toast";
import { DensityProvider } from "@/client/contexts/DensityContext";
import { ThemeProvider } from "@/client/contexts/ThemeContext";
import { App } from "@/desktop/App";
import {
  commands,
  events,
  type OnboardingStep,
  type Voice_Serialize,
} from "@/desktop/bindings.gen";
import { BackendProvider } from "@/desktop/lib/backend";
import { installMock } from "@/desktop/lib/mock";

function open(step: OnboardingStep) {
  installMock(step);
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
const press = async (name: string | RegExp) =>
  fireEvent.click(await screen.findByRole("button", { name }));
const title = (name: string) =>
  screen.findByRole("heading", { level: 1, name });

test("the steps are only the ones of what the person chose", async () => {
  open("welcome");
  await press(/^Dictate text/);
  // Reading alone, on a Mac: choose, download, allow, try and done.
  await screen.findByRole("img", { name: "Step 1 of 5" });
  await press(/^Hear text read aloud/);
  const next = screen.getByRole("button", { name: "Continue" });
  await screen.findByText("Choose at least one option.");
  expect(next.hasAttribute("disabled")).toBe(true);
});

// Until macOS 15, WebKit gives every button `align-items: flex-start`, and the check mark left the corner.
test("the rows of a choice take the whole width of the card", async () => {
  open("welcome");
  for (const name of [/^Dictate text/, /^Hear text read aloud/]) {
    const card = await screen.findByRole("button", { name });
    expect([...card.classList]).toContain("items-stretch");
  }
});

test("everything on the list starts to download on the way to the next step", async () => {
  open("downloads");
  await press("Download and continue");
  await title("Access to other apps");
  await press("Back");
  await screen.findByRole("progressbar", { name: "Parakeet Ultra" });
  // The voice too, on a computer that already has the voices of the system.
  await screen.findByRole("progressbar", { name: "Canora Portuguese" });
  await screen.findByRole("button", { name: "Continue" });
});

test("the voice on its way shows in the page that listens to a text", async () => {
  open("tryReading");
  await title("Try reading aloud");
  expect(screen.queryByText("Canora Portuguese")).toBeNull();
  await commands.modelDownload("canora");
  await screen.findByRole("progressbar", { name: "Canora Portuguese" });
});

test("a voice that arrives on the page gets ready for the first reading", async () => {
  const voice = (id: string): Voice_Serialize => ({
    id,
    name: id,
    language: "en-US",
    source: null,
    automatic: true,
  });
  let voices = [voice("apple/samantha")];
  const list = spyOn(commands, "voicesList").mockImplementation(async () => [
    ...voices,
  ]);
  const warmUp = spyOn(commands, "voiceWarmUp").mockResolvedValue(null);
  const change = () =>
    act(async () => {
      await events.changed.emit({ topic: "voices" });
      // The answer comes after the event.
      await new Promise((resolve) => setTimeout(resolve));
    });
  try {
    open("tryReading");
    const text = await screen.findByText(/^Hi, I'm the voice of audie/);
    await waitFor(() => expect(warmUp).toHaveBeenCalledTimes(1));
    // The same list again is no reason to do it twice.
    await change();
    expect(warmUp.mock.calls).toEqual([[text.textContent as string]]);
    voices = [voice("kokoro/heart"), ...voices];
    await change();
    expect(warmUp).toHaveBeenCalledTimes(2);
  } finally {
    list.mockRestore();
    warmUp.mockRestore();
  }
});

test("it waits for a permission that is missing", async () => {
  open("permissions");
  await screen.findByText("Allowed");
  const next = screen.getByRole("button", { name: "Continue" });
  expect(next.hasAttribute("disabled")).toBe(true);
});

test("a sentence that arrives in the field is the proof that dictation works", async () => {
  open("tryDictation");
  const field = await screen.findByLabelText("Dictated text");
  fireEvent.change(field, { target: { value: "Bom dia." } });
  await screen.findByText(/Do the same in any app/);
});

test("leaving the steps opens the settings", async () => {
  open("tryReading");
  await press("Resume later");
  await screen.findByRole("navigation");
});
