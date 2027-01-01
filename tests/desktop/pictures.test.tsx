import { afterEach, expect, spyOn, test } from "bun:test";
import * as Tooltip from "@radix-ui/react-tooltip";
import {
  cleanup,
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
import {
  commands,
  type Notice_Serialize as Notice,
} from "@/desktop/bindings.gen";
import { BackendProvider } from "@/desktop/lib/backend";
import { installMock } from "@/desktop/lib/mock";

afterEach(cleanup);

async function openReading(isUbuntu: boolean, notice: Notice | null = null) {
  installMock("finished", notice, null, false, "closed", { isUbuntu });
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
  await screen.findByText("Kokoro-82M");
  return within(await screen.findByRole("region", { name: "Text in images" }));
}

test("on Ubuntu the model of the images is downloaded where they are set up, and can be stopped", async () => {
  const images = await openReading(true);
  images.getByText("PP-OCRv5");
  fireEvent.click(images.getByRole("button", { name: "Download" }));
  await images.findByRole("progressbar");
  fireEvent.click(
    await images.findByRole("button", { name: "Cancel download" }),
  );
  await images.findByRole("button", { name: "Download" });
});

test("where the system reads images there is nothing to download for them", async () => {
  const images = await openReading(false);
  expect(images.queryByRole("button", { name: "Download" })).toBeNull();
});

const MISSING: Notice = {
  code: "picture_model_missing",
  error: { code: "picture_model_missing", params: {} },
};
const REASON = "To read text in images, download this model.";

test("asking for an image without the model takes the person to it, which says why", async () => {
  const shown: Element[] = [];
  const before = Element.prototype.scrollIntoView;
  Element.prototype.scrollIntoView = function () {
    shown.push(this);
  };
  try {
    const images = await openReading(true, MISSING);
    const row = await images.findByText("PP-OCRv5");
    expect(shown.some((element) => element.contains(row))).toBe(true);
    images.getByText(REASON);
    expect(screen.queryByRole("button", { name: "Close" })).toBeNull();
  } finally {
    Element.prototype.scrollIntoView = before;
  }
});

test("the model only says why it is there when it was missed", async () => {
  const images = await openReading(true);
  expect(images.queryByText(REASON)).toBeNull();
});

test("the person can leave the screen of the missing model", async () => {
  await openReading(true, MISSING);
  fireEvent.click(screen.getByRole("button", { name: "History" }));
  await screen.findByRole("heading", { name: "History" });
  fireEvent.click(screen.getByRole("button", { name: "Reading" }));
  await screen.findByText("PP-OCRv5");
  await waitFor(() => expect(screen.queryByText(REASON)).toBeNull());
});

test("a refusal is only undone by its button", async () => {
  const refused = {
    code: "speech_failed",
    error: { code: "screen_refused", params: {} },
  };
  await openReading(true, refused);
  const asked = spyOn(commands, "askAboutScreenAgain");
  try {
    screen.getByText("audie doesn't have permission to see your screen.");
    expect(screen.queryByText(/other apps/)).toBeNull();
    expect(asked).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Ask again" }));
    expect(asked).toHaveBeenCalledTimes(1);
  } finally {
    asked.mockRestore();
  }
});

test("a refusal shared with other apps says that they may ask again too", async () => {
  await openReading(true, {
    code: "speech_failed",
    error: { code: "screen_refused_shared", params: {} },
  });
  screen.getByText(/other apps you refused may ask again too/);
  screen.getByRole("button", { name: "Ask again" });
});
