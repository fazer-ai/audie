import { expect, spyOn, test } from "bun:test";
import * as Tooltip from "@radix-ui/react-tooltip";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { ToastProvider } from "@/client/components/Toast";
import { DensityProvider } from "@/client/contexts/DensityContext";
import { ThemeProvider } from "@/client/contexts/ThemeContext";
import { App } from "@/desktop/App";
import {
  commands,
  type Notice_Serialize as Notice,
} from "@/desktop/bindings.gen";
import { BackendProvider } from "@/desktop/lib/backend";
import { installMock } from "@/desktop/lib/mock";

function open(notice: Notice | null = null) {
  installMock("finished", notice);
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
const click = async (name: string) =>
  fireEvent.click(await screen.findByRole("button", { name }));
const write = async (label: RegExp, value: string) =>
  fireEvent.change(await screen.findByLabelText(label), { target: { value } });

test("a suggestion shows and takes no errors, and an address that is not one stays here", async () => {
  open();
  await click("Send feedback");
  await screen.findByText("speech_failed.engine_failed");
  fireEvent.click(screen.getByRole("radio", { name: "Suggestion" }));
  expect(screen.queryByText("speech_failed.engine_failed")).toBeNull();
  await screen.findByText("macOS 27.3 (aarch64)");

  const send = spyOn(commands, "feedbackSend");
  await write(/What would you like to see/, "  Uma voz mais grave ");
  await write(/Your email/, "ana@");
  await click("Send to fazer.ai");
  await screen.findByText("Check the email address.");
  expect(send).not.toHaveBeenCalled();

  await write(/Your email/, "ana@example.com");
  await click("Send to fazer.ai");
  await waitFor(() =>
    expect(send).toHaveBeenCalledWith({
      kind: "suggestion",
      message: "Uma voz mais grave",
      email: "ana@example.com",
      locale: "en",
    }),
  );
  await screen.findByText("Sent. Thank you!");
  send.mockRestore();
});

test("a look at another section keeps what was written, and a failure keeps it too", async () => {
  open();
  await click("Send feedback");
  fireEvent.click(await screen.findByRole("radio", { name: "Suggestion" }));
  await write(/What would you like to see/, "Ainda escrevendo");
  await click("Back");
  await click("Send feedback");
  const send = spyOn(commands, "feedbackSend").mockRejectedValue({
    code: "disk_failed",
    params: {},
  });
  await screen.findByDisplayValue("Ainda escrevendo");
  await click("Send to fazer.ai");
  await screen.findByText("Could not write to the disk.");
  await screen.findByDisplayValue("Ainda escrevendo");
  // The screen for it is this one.
  expect(screen.queryByRole("button", { name: "Report" })).toBeNull();
  send.mockRestore();
});

test("an error of ours can be reported from its notice, as a problem", async () => {
  open({ code: "speech_failed", error: { code: "engine_failed", params: {} } });
  await click("Report");
  await screen.findByLabelText(/What happened/);
  expect(screen.queryByRole("button", { name: "Report" })).toBeNull();
});

test("what the person solves alone does not ask for a report", async () => {
  open({ code: "speech_failed", error: { code: "no_selection", params: {} } });
  await screen.findByText("Could not read the text.");
  expect(screen.queryByRole("button", { name: "Report" })).toBeNull();
});
