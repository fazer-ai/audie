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
  await screen.findByRole("button", { name: "Resume later" });
  await settle();
  // The window closes on the way, when the settings of the system open.
  cleanup();
  openWindow();
  const leave = await screen.findByRole("button", {
    name: "Resume later",
  });
  fireEvent.click(leave);
  await screen.findByRole("navigation", { name: "Sections" });
  await settle();
  expect(card()).toBeNull();
  cleanup();
  openWindow();
  await screen.findByRole("region", { name: /^audie Pro/ });
});

test("the card signs the address up, and stays when that did not work", async () => {
  start("due");
  const { invoke } = internals();
  let isBroken = true;
  const sent: unknown[] = [];
  internals().invoke = (command, ...rest) => {
    if (command !== "waitlist_join") return invoke(command, ...rest);
    if (isBroken) return Promise.reject({ code: "disk_failed", params: {} });
    sent.push(rest[0]);
    return Promise.resolve("sent");
  };
  fireEvent.click(await screen.findByRole("button", { name: "Notify me" }));
  const join = await screen.findByRole("button", { name: "Notify me" });
  const email = screen.getByLabelText("Your email");
  fireEvent.change(email, { target: { value: "ana@" } });
  fireEvent.click(join);
  await screen.findByText("Invalid email. Check the address.");
  fireEvent.change(email, { target: { value: " ana@example.com " } });
  fireEvent.click(join);
  await settle();
  // Still there, behind the window.
  expect(screen.queryByLabelText("Your email")).not.toBeNull();
  isBroken = false;
  fireEvent.click(join);
  await settle();
  expect(sent).toEqual([{ email: "ana@example.com", locale: "en" }]);
  expect(card()).toBeNull();
  await screen.findByText("Done. We'll email you when Pro is out.");
});

test.each([
  ["offline", /^No connection now\. audie saved your email/],
  ["tooMany", /^Too many attempts\. audie saved your email/],
  ["notTaken", /^Couldn't sign you up now\. audie saved your email/],
])(
  "a sign-up that is %s says so, and that it is kept",
  async (outcome, says) => {
    start("due");
    answer(() => Promise.resolve(outcome));
    await join();
    await screen.findByText(says);
    expect(card()).toBeNull();
  },
);

test("an address the server refuses is said by the field, which keeps it", async () => {
  start("due");
  answer(() => Promise.reject({ code: "email_refused", params: {} }));
  await join();
  await screen.findByText("Invalid email. Check the address.");
  const email = screen.getByLabelText<HTMLInputElement>("Your email");
  expect(email.value).toBe("ana@example.com");
});

function answer(waitlist: () => Promise<unknown>) {
  const { invoke } = internals();
  internals().invoke = (command, ...rest) =>
    command === "waitlist_join" ? waitlist() : invoke(command, ...rest);
}

async function join() {
  fireEvent.click(await screen.findByRole("button", { name: "Notify me" }));
  const email = await screen.findByLabelText("Your email");
  fireEvent.change(email, { target: { value: "ana@example.com" } });
  fireEvent.click(screen.getByRole("button", { name: "Notify me" }));
  await settle();
}
