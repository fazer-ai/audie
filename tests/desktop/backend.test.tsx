import { beforeEach, expect, test } from "bun:test";
import { mockIPC } from "@tauri-apps/api/mocks";
import { act, render, screen, waitFor } from "@testing-library/react";
import { ToastProvider } from "@/client/components/Toast";
import type { SettingsDocument_Serialize as SettingsDocument } from "@/desktop/bindings.gen";
import { BackendProvider, useBackend } from "@/desktop/lib/backend";
import { installMock } from "@/desktop/lib/mock";

let backend: ReturnType<typeof useBackend>;

function Probe() {
  backend = useBackend();
  return <output>{backend.settings.reading.speed}</output>;
}

async function open() {
  render(
    <ToastProvider>
      <BackendProvider>
        <Probe />
      </BackendProvider>
    </ToastProvider>,
  );
  await waitFor(() => expect(backend).toBeDefined());
}

const speed = (value: number) => () =>
  backend.change((s) => ({ ...s, reading: { ...s.reading, speed: value } }));

// The Rust store: refuses a save made on an old revision.
function installStore({ onSave }: { onSave?: (store: Store) => void } = {}) {
  installMock();
  const store: Store = { document: undefined as never, saves: 0 };
  // biome-ignore lint/suspicious/noExplicitAny: the invoke of the mock, wrapped
  const mocked = (window as any).__TAURI_INTERNALS__.invoke;
  mockIPC(
    async (command, args) => {
      if (command === "settings_get") {
        store.document ??= await mocked("settings_get", {});
        return store.document;
      }
      if (command === "settings_save") {
        store.saves += 1;
        onSave?.(store);
        const { document } = args as { document: SettingsDocument };
        if (document.revision !== store.document.revision) {
          throw { code: "settings_changed", params: {} };
        }
        store.document = { ...document, revision: document.revision + 1 };
        return store.document;
      }
      return mocked(command, args);
    },
    { shouldMockEvents: true },
  );
  return store;
}
interface Store {
  document: SettingsDocument;
  saves: number;
}

beforeEach(() => {
  backend = undefined as never;
});

test("two changes in a row are both kept", async () => {
  const store = installStore();
  await open();
  await act(async () => {
    const first = speed(200)();
    const second = backend.change((s) => ({ ...s, theme: "dark" }));
    await Promise.all([first, second]);
  });
  expect(store.document.settings.reading.speed).toBe(200);
  expect(store.document.settings.theme).toBe("dark");
  expect(store.saves).toBe(2);
});

test("a change made elsewhere at the same time survives this one", async () => {
  const store = installStore({
    onSave: (s) => {
      if (s.saves > 1) return;
      s.document = {
        revision: s.document.revision + 1,
        settings: { ...s.document.settings, launchAtLogin: true },
      };
    },
  });
  await open();
  await act(speed(300));
  expect(store.document.settings.launchAtLogin).toBe(true);
  expect(store.document.settings.reading.speed).toBe(300);
});

test("a save that fails says so and keeps the value on screen", async () => {
  installStore({
    onSave: () => {
      throw { code: "settings_not_saved", params: {} };
    },
  });
  await open();
  await act(speed(300));
  expect(await screen.findByText(/Could not save the settings/)).toBeDefined();
  expect(backend.settings.reading.speed).toBe(100);
});
