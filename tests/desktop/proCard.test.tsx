import { afterEach, expect, jest, test } from "bun:test";
import * as Tooltip from "@radix-ui/react-tooltip";
import {
  act,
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
import type { OnboardingStep, ProCard } from "@/desktop/bindings.gen";
import { BackendProvider } from "@/desktop/lib/backend";
import { installMock } from "@/desktop/lib/mock";

interface Internals {
  invoke: (command: string, ...rest: unknown[]) => Promise<unknown>;
}

afterEach(() => {
  jest.useRealTimers();
});

const internals = () =>
  (window as unknown as { __TAURI_INTERNALS__: Internals }).__TAURI_INTERNALS__;

function openWindow() {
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
const start = (proCard: ProCard, step: OnboardingStep = "finished") => {
  installMock(step, null, null, false, proCard);
  openWindow();
};
const settle = () => act(async () => {});
const card = () => screen.queryByRole("region", { name: /^audie Pro/ });

test("the second opening of the window shows the card, and closing it is for good", async () => {
  start("new");
  await screen.findByRole("navigation", { name: "Sections" });
  await settle();
  expect(card()).toBeNull();
  cleanup();
  openWindow();
  const shown = await screen.findByRole("region", { name: /^audie Pro/ });
  fireEvent.click(within(shown).getByRole("button", { name: "Close" }));
  await settle();
  expect(card()).toBeNull();
  cleanup();
  openWindow();
  await screen.findByRole("navigation", { name: "Sections" });
  expect(card()).toBeNull();
});

test("an hour with the window open shows the card in the first opening", async () => {
  jest.useFakeTimers();
  start("new");
  await settle();
  await settle();
  act(() => jest.advanceTimersByTime(3_599_000));
  await settle();
  expect(card()).toBeNull();
  act(() => jest.advanceTimersByTime(1_000));
  await settle();
  expect(card()).not.toBeNull();
});

test("the first steps have no card, and leaving them is still the first opening", async () => {
  start("new", "tryReading");
  await screen.findByRole("button", { name: "Set it up later" });
  await settle();
  // The window closes on the way, when the settings of the system open.
  cleanup();
  openWindow();
  const leave = await screen.findByRole("button", { name: "Set it up later" });
  fireEvent.click(leave);
  await screen.findByRole("navigation", { name: "Sections" });
  await settle();
  expect(card()).toBeNull();
  cleanup();
  openWindow();
  await screen.findByRole("region", { name: /^audie Pro/ });
});

test("the card goes away with the waitlist open, and stays when it did not open", async () => {
  start("due");
  const { invoke } = internals();
  let isBroken = true;
  const pages: unknown[] = [];
  internals().invoke = (command, ...rest) => {
    if (command !== "page_open") return invoke(command, ...rest);
    if (isBroken) return Promise.reject({ code: "open_failed", params: {} });
    pages.push(rest[0]);
    return Promise.resolve(null);
  };
  const join = await screen.findByRole("button", { name: "Let me know" });
  fireEvent.click(join);
  await settle();
  expect(card()).not.toBeNull();
  isBroken = false;
  fireEvent.click(join);
  await settle();
  expect(pages).toEqual([{ page: "waitlist" }]);
  expect(card()).toBeNull();
});
