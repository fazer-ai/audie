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

interface Internals {
  invoke: (command: string, ...rest: unknown[]) => Promise<unknown>;
}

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

const text = (id: string | RegExp) => screen.findByText(id);
const field = (name: string) =>
  screen.findByRole("button", { name: new RegExp(`^${name}`) });
const FOR_DICTATION = "Dictation model";

async function connect(key = "sk-test") {
  await goTo("Advanced");
  fireEvent.click(await screen.findByRole("radio", { name: "OpenAI" }));
  fireEvent.change(await screen.findByLabelText("Service key"), {
    target: { value: key },
  });
  await press("Save key");
}

test("what needs the AI says what is missing, and can be tried once a service is connected", async () => {
  open();
  await goTo("Advanced");
  fireEvent.click(
    await screen.findByRole("switch", {
      name: "Improve before reading",
    }),
  );
  const missing = /^Connect a service/;
  await text(missing);
  expect(screen.queryByRole("button", { name: "Test" })).toBeNull();
  await connect();
  await text("Service connected");
  // Until audie picks the model from the list.
  await waitFor(() => expect(screen.queryAllByText(missing).length).toBe(0));
  // Reading comes first, and dictation has a test of its own because of its shortcut.
  const [test] = await screen.findAllByRole("button", { name: "Test" });
  fireEvent.click(test as HTMLElement);
  const [after] = await screen.findAllByRole("region", { name: "Result" });
  await within(after as HTMLElement).findByText(/setenta vírgula um por cento/);
  // The ones of the pronunciations have only an icon.
  await text("Listen");
});

test("the answer being read has a button to stop it, until it ends or the person leaves", async () => {
  open();
  const internals = (window as unknown as { __TAURI_INTERNALS__: Internals })
    .__TAURI_INTERNALS__;
  const { invoke } = internals;
  let end = { resolve: () => {}, reject: (_: unknown) => {} };
  const asked: string[] = [];
  internals.invoke = (command, ...rest) => {
    if (command === "preview_stop") {
      asked.push(command);
      end.resolve();
    }
    if (command !== "preview_end") return invoke(command, ...rest);
    return new Promise<void>((resolve, reject) => {
      end = { resolve, reject };
    });
  };
  await connect();
  fireEvent.click(
    await screen.findByRole("switch", { name: "Improve before reading" }),
  );
  const listen = async () => {
    fireEvent.click(await text("Listen"));
    await text("Stop reading");
    expect(screen.queryByText("Listen")).toBeNull();
  };
  const [test] = await screen.findAllByRole("button", { name: "Test" });
  fireEvent.click(test as HTMLElement);
  await listen();
  end.resolve();
  await listen();
  end.reject({ code: "engine_failed", params: {} });
  await text(/stopped working/);
  await listen();
  asked.length = 0;
  fireEvent.click(await text("Stop reading"));
  await text("Listen");
  expect(asked).toEqual(["preview_stop"]);
  await listen();
  asked.length = 0;
  await goTo("About");
  await waitFor(() => expect(asked).toEqual(["preview_stop"]));
});

test("a saved key stays in its place, hidden, until another one replaces it", async () => {
  open();
  await connect();
  const label = "Service key";
  await screen.findByRole("button", { name: "Change key" });
  const saved = await screen.findByLabelText<HTMLInputElement>(label);
  expect(saved.readOnly).toBe(true);
  expect(saved.value).toMatch(/^•+x7Qa$/);
  await press("Change key");
  const typed = await screen.findByLabelText<HTMLInputElement>(label);
  expect(typed.value).toBe("");
  await press("Cancel");
  await press("Delete key");
  await screen.findByRole("button", { name: "Save key" });
  expect((await field(FOR_DICTATION)).textContent).toContain(
    "Save your key first",
  );
});

test("the models load in their place, and audie picks one", async () => {
  open();
  await connect();
  await waitFor(async () =>
    expect((await field(FOR_DICTATION)).textContent).toContain(
      "Finding models",
    ),
  );
  await text("Service connected");
  expect((await field(FOR_DICTATION)).textContent).toBe("gpt-6-luna");
  fireEvent.click(await field(FOR_DICTATION));
  fireEvent.click(await screen.findByRole("option", { name: "gpt-5.4-mini" }));
  await waitFor(async () =>
    expect((await field(FOR_DICTATION)).textContent).toBe("gpt-5.4-mini"),
  );
});

test("a key the service refuses says so and can be tried again", async () => {
  open();
  await connect("wrong");
  await text(/rejected your key/);
  expect(screen.queryByText("Service connected")).toBeNull();
  await press("Try again");
  await text(/rejected your key/);
  // Another key in the place of that one asks for the models again.
  await press("Change key");
  fireEvent.change(await screen.findByLabelText("Service key"), {
    target: { value: "sk-test" },
  });
  await press("Save key");
  await text("Service connected");
});

test("a model is found by its name, by the keyboard, and one off the list can be typed", async () => {
  open();
  await connect();
  await text("Service connected");
  fireEvent.keyDown(await field(FOR_DICTATION), { key: "ArrowDown" });
  const search = await screen.findByRole("combobox", {
    name: "Search by name",
  });
  // Only what can answer is offered.
  expect(screen.queryByRole("option", { name: "whisper-1" })).toBeNull();
  const active = () =>
    document.getElementById(search.getAttribute("aria-activedescendant") ?? "")
      ?.textContent;
  expect(active()).toBe("gpt-6-luna");
  fireEvent.keyDown(search, { key: "ArrowDown" });
  const next = active();
  expect(next).not.toBe("gpt-6-luna");
  fireEvent.keyDown(search, { key: "Enter" });
  await waitFor(async () =>
    expect((await field(FOR_DICTATION)).textContent).toBe(next as string),
  );
  fireEvent.click(await field(FOR_DICTATION));
  const again = await screen.findByRole("combobox", {
    name: "Search by name",
  });
  fireEvent.change(again, { target: { value: "my-own" } });
  await text("No model with that name");
  fireEvent.keyDown(again, { key: "Enter" });
  await waitFor(async () =>
    expect((await field(FOR_DICTATION)).textContent).toBe("my-own"),
  );
});

test("a prompt being written is kept by the click that leaves it", async () => {
  open();
  await goTo("Advanced");
  fireEvent.click(
    await screen.findByRole("switch", { name: "Improve before typing" }),
  );
  await press("New instruction");
  await screen.findByLabelText("Name");
  fireEvent.change(await screen.findByLabelText("Instructions"), {
    target: { value: "Answer in verse." },
  });
  // Leaving the field saves, and so does the switch, in the same moment.
  fireEvent.blur(screen.getByLabelText("Instructions"));
  fireEvent.click(
    screen.getByRole("switch", { name: "Improve before typing" }),
  );
  await goTo("Reading");
  await goTo("Advanced");
  const always = await screen.findByRole("switch", {
    name: "Improve before typing",
  });
  expect(always.getAttribute("aria-checked")).toBe("false");
  fireEvent.click(always);
  await screen.findByDisplayValue("Answer in verse.");
  await press("Delete");
  const ofTheApp = "Fix the spelling and the punctuation.";
  // One of the app is edited in its own place, and can come back.
  const field = await screen.findByDisplayValue(ofTheApp);
  fireEvent.change(field, { target: { value: "Fix it all." } });
  fireEvent.blur(field);
  await press("Restore default");
  await screen.findByDisplayValue(ofTheApp);
  // Left empty, it is the one of the app again, and not before the person leaves it.
  const again = screen.getByDisplayValue(ofTheApp);
  fireEvent.change(again, { target: { value: "" } });
  expect(screen.queryByDisplayValue(ofTheApp)).toBeNull();
  fireEvent.blur(again);
  await screen.findByDisplayValue(ofTheApp);
  expect(screen.queryByRole("button", { name: "Restore default" })).toBeNull();
  expect(
    screen.queryByRole("option", { name: "Untitled instruction" }),
  ).toBeNull();
});

test("the instructions of audie follow the language of the app, and the person's own stay", async () => {
  const english = "Rewrite the text the way a person would read it aloud.";
  const portuguese = "Reescreva o texto como uma pessoa leria em voz alta.";
  const write = async (now: string, next: string) => {
    const field = await screen.findByDisplayValue(now);
    fireEvent.change(field, { target: { value: next } });
    fireEvent.blur(field);
  };
  const speak = async (general: string, menu: RegExp, language: string) => {
    await goTo(general);
    fireEvent.keyDown(await screen.findByRole("button", { name: menu }), {
      key: "Enter",
    });
    fireEvent.click(
      await screen.findByRole("menuitemradio", { name: language }),
    );
  };
  open();
  await goTo("Advanced");
  fireEvent.click(
    await screen.findByRole("switch", {
      name: "Improve before reading",
    }),
  );
  await write(english, "Read slowly.");
  await screen.findByRole("button", {
    name: "Restore default",
  });
  // The one of the other language is of the app too, and does not count as the person's.
  await write("Read slowly.", portuguese);
  await screen.findByDisplayValue(english);
  expect(screen.queryByRole("button", { name: "Restore default" })).toBeNull();
  await speak("General", /^App language/, "Português");
  await goTo("Avançado");
  await write(portuguese, "Leia devagar.");
  await speak("Geral", /^Idioma do app/, "English");
  await goTo("Advanced");
  await screen.findByDisplayValue("Leia devagar.");
});
