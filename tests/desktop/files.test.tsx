import { beforeEach, expect, test } from "bun:test";
import * as Tooltip from "@radix-ui/react-tooltip";
import { mockIPC } from "@tauri-apps/api/mocks";
import {
  act,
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
import { events, type FileJob, tauriEvents } from "@/desktop/bindings.gen";
import { BackendProvider } from "@/desktop/lib/backend";
import { installMock } from "@/desktop/lib/mock";

let calls: { command: string; args: unknown }[];
let files: FileJob[];
let refusal: { code: string } | null;

// The mock, with a queue of files the test moves by hand.
beforeEach(() => {
  installMock();
  calls = [];
  files = [];
  refusal = null;
  // biome-ignore lint/suspicious/noExplicitAny: the invoke of the mock, wrapped
  const mocked = (window as any).__TAURI_INTERNALS__.invoke;
  mockIPC(
    (command, args) => {
      if (!command.startsWith("files_")) return mocked(command, args);
      calls.push({ command, args });
      if (command === "files_list") return files;
      if (refusal && command !== "files_cancel") {
        throw { ...refusal, params: {} };
      }
      return null;
    },
    { shouldMockEvents: true },
  );
});

const asked = (command: string) =>
  calls.filter((call) => call.command === command).map(({ args }) => args);

async function open() {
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
  return screen.findByRole("navigation");
}

async function openHistory() {
  const sections = await open();
  fireEvent.click(within(sections).getByRole("button", { name: "History" }));
  return screen.findByRole("region", { name: "Transcribe audio and video" });
}

const show = (next: FileJob[]) =>
  act(async () => {
    files = next;
    await events.changed.emit({ topic: "files" });
  });

const position = { x: 1, y: 1 };

test("each file shows where it is, and can leave the list by its name", async () => {
  const panel = within(await openHistory());
  await show([
    {
      id: 1,
      name: "ata.pdf",
      state: {
        kind: "failed",
        error: { code: "file_unsupported", params: {} },
      },
    },
    { id: 2, name: "aula.mp4", state: { kind: "working", percent: 42 } },
    { id: 3, name: "aula.mp4", state: { kind: "waiting" } },
  ]);
  const rows = await panel.findAllByRole("listitem");
  expect(within(rows[0] as HTMLElement).getByRole("alert").textContent).toBe(
    "ata.pdf: Unsupported file format. Choose another format.",
  );
  const bar = within(rows[1] as HTMLElement).getByRole("progressbar");
  expect(bar.getAttribute("value")).toBe("42");
  within(rows[1] as HTMLElement).getByText("42%");
  within(rows[2] as HTMLElement).getByText("Queued");
  const closing = within(rows[0] as HTMLElement).getByRole("button", {
    name: "Close message: ata.pdf",
  });
  closing.focus();
  fireEvent.click(closing);
  // It keeps the focus only while it can be pressed.
  const pick = panel.getByRole("button", { name: "Choose file" });
  expect((pick as HTMLButtonElement).disabled).toBeFalse();
  // Two of the same name are still two.
  fireEvent.click(
    within(rows[2] as HTMLElement).getByRole("button", {
      name: "Cancel transcription: aula.mp4",
    }),
  );
  expect(asked("files_cancel")).toEqual([{ id: 1 }, { id: 3 }]);
  expect(document.activeElement).toBe(pick);
});

test("a file that has just started has no percent yet", async () => {
  const panel = within(await openHistory());
  await show([
    { id: 1, name: "nota.ogg", state: { kind: "working", percent: 0 } },
  ]);
  await panel.findByText("Transcribing");
  expect(panel.getByRole("progressbar").hasAttribute("value")).toBeFalse();
});

test("the button says why when there is no model", async () => {
  refusal = { code: "model_missing" };
  const panel = within(await openHistory());
  fireEvent.click(panel.getByRole("button", { name: "Choose file" }));
  await screen.findByText(
    "The voice or speech recognition is missing. Download it in settings.",
  );
});

test("files dropped on another screen go to the history", async () => {
  await open();
  await act(() =>
    tauriEvents.dragEnter.emit({ paths: ["/tmp/a.mp3"], position }),
  );
  screen.getByText("Drop here to transcribe");
  await act(() =>
    tauriEvents.dragDrop.emit({
      paths: ["/tmp/a.mp3", "/tmp/b.mov"],
      position,
    }),
  );
  await screen.findByRole("region", { name: "Transcribe audio and video" });
  expect(screen.queryByText("Drop here to transcribe")).toBeNull();
  expect(asked("files_add")).toEqual([{ paths: ["/tmp/a.mp3", "/tmp/b.mov"] }]);
});

test("a text that is dragged is not a file", async () => {
  await open();
  await act(() => tauriEvents.dragEnter.emit({ paths: [], position }));
  expect(screen.queryByText("Drop here to transcribe")).toBeNull();
  await act(() => tauriEvents.dragDrop.emit({ paths: [], position }));
  expect(
    screen.queryByRole("region", { name: "Transcribe audio and video" }),
  ).toBeNull();
  expect(asked("files_add")).toEqual([]);
});

test("an entry of a file has its name", async () => {
  await openHistory();
  const name = await screen.findByText("Reunião de quinta.m4a");
  const entry = within(name.closest("li") as HTMLElement);
  await waitFor(() => entry.getByLabelText("Transcribed file"));
});
