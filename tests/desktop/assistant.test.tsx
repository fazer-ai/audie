import { expect, test } from "bun:test";
import * as Tooltip from "@radix-ui/react-tooltip";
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
const press = async (name: string) =>
  fireEvent.click(await screen.findByRole("button", { name }));

test("what needs the AI leads to it, and can be tried once it is set up", async () => {
  open();
  fireEvent.click(
    await screen.findByRole("switch", { name: "Prepare the text with AI" }),
  );
  await press("Set up the AI");
  fireEvent.click(await screen.findByRole("radio", { name: "OpenAI" }));
  const key = await screen.findByLabelText("Key");
  fireEvent.change(key, { target: { value: "sk-test" } });
  await press("Save");
  // The key is never shown again.
  await screen.findByText("Kept in the keychain of the system.");
  expect(screen.queryByDisplayValue("sk-test")).toBeNull();
  // The first suggestion the account has is chosen, and only what can answer is offered.
  const model = await screen.findByLabelText<HTMLSelectElement>("Model");
  await waitFor(() => expect(model.value).toBe("gpt-6-luna"));
  within(model).getByRole("option", { name: "gpt-5.4-mini" });
  expect(within(model).queryByRole("option", { name: "whisper-1" })).toBeNull();
  await goTo("Reading");
  await screen.findByRole("button", { name: "See how it comes out" });
  expect(screen.queryByRole("button", { name: "Set up the AI" })).toBeNull();
});

test("a prompt being written is kept by the click that leaves it", async () => {
  open();
  await goTo("Dictation");
  fireEvent.click(
    await screen.findByRole("switch", { name: "In every dictation" }),
  );
  await press("New");
  await screen.findByLabelText("Name of the prompt");
  fireEvent.change(await screen.findByLabelText("Instructions"), {
    target: { value: "Answer in verse." },
  });
  // Leaving the field saves, and so does the switch, in the same moment.
  fireEvent.blur(screen.getByLabelText("Instructions"));
  fireEvent.click(screen.getByRole("switch", { name: "In every dictation" }));
  await goTo("Reading");
  await goTo("Dictation");
  const always = await screen.findByRole("switch", {
    name: "In every dictation",
  });
  expect(always.getAttribute("aria-checked")).toBe("false");
  fireEvent.click(always);
  await screen.findByDisplayValue("Answer in verse.");
  await press("Delete this prompt");
  await screen.findByDisplayValue("Fix the spelling and the punctuation.");
});
