import { afterEach, beforeEach, expect, setSystemTime, test } from "bun:test";
import * as Tooltip from "@radix-ui/react-tooltip";
import { mockIPC } from "@tauri-apps/api/mocks";
import {
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { ToastProvider } from "@/client/components/Toast";
import { DensityProvider } from "@/client/contexts/DensityContext";
import { ThemeProvider } from "@/client/contexts/ThemeContext";
import { App } from "@/desktop/App";
import { BackendProvider } from "@/desktop/lib/backend";
import { installMock } from "@/desktop/lib/mock";

// The clock of the mock stands still until a test moves it. It says a word each 400 ms.
const START = Date.UTC(2026, 0, 5, 12);
const WORD_MS = 400;
const moveClock = (words: number) =>
  setSystemTime(new Date(Date.now() + words * WORD_MS));
afterEach(() => {
  setSystemTime();
});

let calls: { command: string; args: unknown }[];

// The mock, with what the window asks of it written down.
beforeEach(() => {
  setSystemTime(new Date(START));
  installMock();
  calls = [];
  // biome-ignore lint/suspicious/noExplicitAny: the invoke of the mock, wrapped
  const mocked = (window as any).__TAURI_INTERNALS__.invoke;
  mockIPC(
    (command, args) => {
      calls.push({ command, args });
      return mocked(command, args);
    },
    { shouldMockEvents: true },
  );
});

const asked = (command: string) =>
  calls.filter((call) => call.command === command).map(({ args }) => args);

async function open(section: string) {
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
  const sections = await screen.findByRole("navigation");
  fireEvent.click(within(sections).getByRole("button", { name: section }));
}

async function openHistory() {
  await open("History");
  const items = await screen.findAllByRole("listitem");
  // Entry 1 is a reading and a favorite, 3 a dictation that was tidied, 4 has no sound.
  return (index: number) => within(items[index] as HTMLElement);
}

const marked = () => document.querySelector("[data-spoken]")?.textContent;

test("an entry plays with its word marked, and a click on another goes there", async () => {
  const entry = await openHistory();
  fireEvent.click(entry(1).getByRole("button", { name: "Listen" }));
  await waitFor(() => expect(marked()).toBe("Reading"));
  moveClock(1);
  await waitFor(() => expect(marked()).toBe("aloud"));
  fireEvent.click(entry(1).getByText("eye"));
  await waitFor(() => expect(marked()).toBe("eye"));
  expect(asked("history_play")).toEqual([
    { id: "1", at: 0 },
    { id: "1", at: 7 * WORD_MS },
  ]);
  // At the end it can be heard again.
  moveClock(2);
  await entry(1).findByRole("button", { name: "Listen" });
  expect(marked()).toBeUndefined();
});

test("a pause keeps the word, and the reading goes on from it", async () => {
  const entry = await openHistory();
  fireEvent.click(entry(1).getByRole("button", { name: "Listen" }));
  await waitFor(() => expect(marked()).toBe("Reading"));
  moveClock(1);
  await waitFor(() => expect(marked()).toBe("aloud"));
  fireEvent.click(entry(1).getByRole("button", { name: "Pause" }));
  const resume = await entry(1).findByRole("button", { name: "Listen" });
  moveClock(3);
  expect(marked()).toBe("aloud");
  fireEvent.click(resume);
  await entry(1).findByRole("button", { name: "Pause" });
  expect(asked("history_pause")).toEqual([{ paused: true }, { paused: false }]);
  expect(asked("history_play")).toHaveLength(1);
});

test("one player is open at a time, and none is left without its controls", async () => {
  const entry = await openHistory();
  fireEvent.click(entry(1).getByRole("button", { name: "Listen" }));
  await entry(1).findByRole("slider");
  fireEvent.click(entry(2).getByRole("button", { name: "Listen" }));
  await entry(2).findByRole("slider");
  expect(entry(1).queryByRole("slider")).toBeNull();
  const stops = asked("history_stop").length;
  // Entry 2 is not a favorite, so it leaves the list.
  fireEvent.click(screen.getByRole("button", { name: "Favorites" }));
  await waitFor(() => expect(screen.getAllByRole("listitem")).toHaveLength(1));
  await waitFor(() => expect(asked("history_stop")).toHaveLength(stops + 1));
  fireEvent.click(screen.getByRole("button", { name: "Listen" }));
  await screen.findByRole("slider");
  fireEvent.click(screen.getByRole("button", { name: "About" }));
  await waitFor(() => expect(asked("history_stop")).toHaveLength(stops + 2));
});

test("the slider goes where it is let go", async () => {
  const entry = await openHistory();
  fireEvent.click(entry(1).getByRole("button", { name: "Listen" }));
  const slider = await entry(1).findByRole("slider");
  fireEvent.change(slider, { target: { value: "2000" } });
  expect(asked("history_play")).toHaveLength(1);
  fireEvent.pointerUp(slider);
  await waitFor(() =>
    expect(asked("history_play").at(-1)).toEqual({ id: "1", at: 2000 }),
  );
  fireEvent.keyDown(slider, { key: "ArrowLeft" });
  fireEvent.keyUp(slider, { key: "ArrowLeft" });
  await waitFor(() =>
    expect(asked("history_play").at(-1)).toEqual({ id: "1", at: 0 }),
  );
});

test("an entry with no sound has nothing to play", async () => {
  const entry = await openHistory();
  expect(entry(4).queryByRole("button", { name: "Listen" })).toBeNull();
});

test("what was heard shows only where the text is another one", async () => {
  const entry = await openHistory();
  expect(
    screen.getAllByRole("button", { name: "Show original dictation" }),
  ).toHaveLength(1);
  fireEvent.click(
    entry(3).getByRole("button", { name: "Show original dictation" }),
  );
  await entry(3).findByText(/hum no mesmo horário/);
  fireEvent.click(entry(3).getByRole("button", { name: "Show typed text" }));
  await waitFor(() => expect(entry(3).queryByText(/hum no mesmo/)).toBeNull());
});

test("keeping the sound and for how long are changed apart", async () => {
  await open("General");
  fireEvent.click(
    screen.getByRole("switch", {
      name: "Save audio",
    }),
  );
  fireEvent.change(screen.getByRole("combobox", { name: "Delete after" }), {
    target: { value: "year" },
  });
  await waitFor(() =>
    expect(asked("settings_save").at(-1)).toMatchObject({
      document: { settings: { history: { keep: "year", keepAudio: false } } },
    }),
  );
});
