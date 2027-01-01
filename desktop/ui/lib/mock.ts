import { mockIPC } from "@tauri-apps/api/mocks";
import {
  type Access,
  type AppStatus_Serialize as AppStatus,
  type AssistantTexts,
  type Devices,
  events,
  type FeedbackContext,
  type FileJob,
  type HistoryEntry_Serialize as HistoryEntry,
  type HistoryPage_Serialize as HistoryPage,
  type HistoryPlayback,
  type HistoryQuery_Deserialize as HistoryQuery,
  type HistoryTrack,
  type Language,
  type Model_Serialize as Model,
  type ModelState_Serialize as ModelState,
  type Notice_Serialize as Notice,
  type OnboardingStep,
  type ProCard,
  type SettingsDocument_Serialize as SettingsDocument,
  type Topic,
  type UpdateState_Serialize as UpdateState,
  type Voice_Serialize as Voice,
} from "@/desktop/bindings.gen";

export const PRO_CARD = "mock:proCard";

// The Rust side for a page opened in a browser: enough to work on a screen without building the app.
// `step` is where the first steps are.
export function installMock(
  step: OnboardingStep = "finished",
  notice: Notice | null = null,
  highlightProblem: string | null = null,
  intelOnApple = false,
  proCard: ProCard = "new",
  store: {
    fromStore?: boolean;
    loginBlocked?: boolean;
    microphone?: Access;
    // Ubuntu, where the text of an image comes from a model.
    isUbuntu?: boolean;
  } = {},
) {
  let document: SettingsDocument = {
    revision: 0,
    settings: {
      language: "system",
      theme: "system",
      launchAtLogin: false,
      checkForUpdates: true,
      bar: "bottom",
      barText: false,
      reading: {
        shortcut: "option+shift+s",
        pauseShortcut: null,
        screenShortcut: null,
        voices: {},
        speed: 100,
        highlight: { enabled: true, style: "marker", color: "yellow" },
        outputDevice: null,
        spellOut: true,
        rewrite: { enabled: false, instructions: null },
        dictionary: [
          {
            term: "WhatsApp",
            replacement: "uátsápi",
            caseSensitive: true,
            enabled: true,
          },
        ],
        keepHistory: true,
      },
      dictation: {
        shortcut: "option+space",
        activation: "holdOrToggle",
        model: null,
        spokenLanguage: null,
        microphone: null,
        fillers: "sounds",
        words: ["fazer.ai"],
        tidy: {
          always: false,
          shortcut: "option+shift+space",
          prompt: "clean",
          prompts: [],
        },
        send: "nothing",
        sounds: "off",
        keepHistory: true,
      },
      assistant: {
        address: "",
        model: "",
        readingModel: null,
        effort: "automatic",
        wait: 15,
      },
      history: { keep: "month", keepAudio: true },
      onboarding: { step, reading: true, dictation: true },
      proCard,
    },
  };
  let status: AppStatus = {
    activity: { kind: "idle" },
    permissions: {
      accessibility: store.fromStore ? "notNeeded" : "notAsked",
      microphone: store.microphone ?? "full",
      screen: store.fromStore || store.isUbuntu ? "notNeeded" : "denied",
      shortcuts: "notNeeded",
      support: "notNeeded",
    },
    notice,
    refusedShortcuts: [],
  };
  let models: Model[] = [
    model("parakeet", "transcription", "Parakeet Ultra", [
      "pt",
      "en",
      "es",
      "fr",
    ]),
    model("kokoro", "voices", "Kokoro-82M", ["pt", "en"]),
  ];
  if (store.isUbuntu) {
    const languages = ["pt", "en", "es", "fr"];
    models.push(model("pp-ocrv5", "pictures", "PP-OCRv5", languages));
  }
  let history: HistoryEntry[] = Array.from({ length: 45 }, (_, index) => ({
    id: String(index),
    kind: index % 3 === 0 ? "dictation" : "reading",
    text: SAMPLES[index % SAMPLES.length] ?? "",
    at: new Date(Date.UTC(2026, 0, 5, 12) - index * 3_600_000).toISOString(),
    truncated: false,
    favorite: index === 1,
    hasAudio: index !== 4,
    wasEdited: index === 3,
    file: index === 6 ? "Reunião de quinta.m4a" : null,
  }));
  let files: FileJob[] = [];
  let lastFile = 0;
  let isTranscribing = false;
  const setFile = (id: number, state: FileJob["state"] | null) => {
    files = files.flatMap((file) => {
      if (file.id !== id) return [file];
      return state ? [{ ...file, state }] : [];
    });
    changed("files");
  };
  const addFiles = (names: string[]) => {
    const canHear = models.some(
      (m) => m.kind === "transcription" && m.state.kind === "installed",
    );
    if (!canHear) throw { code: "model_missing", params: {} };
    const waiting = names.map((name) => ({
      id: ++lastFile,
      name,
      state: { kind: "waiting" as const },
    }));
    files = [...files, ...waiting];
    changed("files");
    if (!isTranscribing) void transcribe();
  };
  const transcribe = async () => {
    isTranscribing = true;
    for (;;) {
      const file = files.find(({ state }) => state.kind === "waiting");
      if (!file) break;
      const isHere = () => files.some(({ id }) => id === file.id);
      for (let percent = 0; percent < 100 && isHere(); percent += 10) {
        setFile(file.id, { kind: "working", percent });
        await new Promise((resolve) => setTimeout(resolve, 300));
      }
      if (!isHere()) continue;
      if (file.name.endsWith(".pdf")) {
        const error = { code: "file_unsupported", params: {} };
        setFile(file.id, { kind: "failed", error });
        continue;
      }
      setFile(file.id, null);
      history = [
        {
          id: `file-${file.id}`,
          kind: "dictation",
          text: SAMPLES[2] ?? "",
          at: new Date().toISOString(),
          truncated: false,
          favorite: false,
          hasAudio: true,
          wasEdited: false,
          file: file.name,
        },
        ...history,
      ];
      changed("history");
    }
    isTranscribing = false;
  };
  let key = "";
  let playback: { id: string; from: number; since: number | null } | null =
    null;
  const playbackNow = (): HistoryPlayback | null => {
    if (!playback) return null;
    const { id, from, since } = playback;
    const at = from + (since === null ? 0 : Date.now() - since);
    if (at >= trackOf(id).duration) {
      playback = null;
      changed("playback");
      return null;
    }
    return { id, playing: since !== null, at };
  };
  const trackOf = (id: string) =>
    track(history.find((entry) => entry.id === id)?.text ?? "");
  // What is being said to be heard, over when it is stopped too.
  let said: Promise<void> | null = null;
  let hush = () => {};
  const say = (text: string) => {
    hush();
    said = new Promise((resolve) => {
      hush = resolve;
      setTimeout(resolve, text.split(/\s+/).length * WORD_MS);
    });
  };
  let update: UpdateState = { kind: "upToDate" };
  const changed = (topic: Topic) => void events.changed.emit({ topic });
  const setModel = (id: string, state: ModelState) => {
    models = models.map((m) => (m.id === id ? { ...m, state } : m));
    changed("models");
  };
  const isDownloading = (id: string) =>
    models.some((m) => m.id === id && m.state.kind === "downloading");
  const download = async (id: string) => {
    for (let percent = 0; percent <= 100; percent += 5) {
      if (percent > 0 && !isDownloading(id)) return;
      setModel(id, { kind: "downloading", percent });
      await new Promise((resolve) => setTimeout(resolve, 200));
    }
    setModel(id, { kind: "installed" });
  };

  mockIPC(
    (command, args) => {
      const { id = "" } = (args ?? {}) as { id?: string };
      switch (command) {
        case "app_info":
          return {
            version: "0.0.0",
            platform: store.isUbuntu
              ? "linux"
              : store.fromStore
                ? "windows"
                : "macos",
            highlightProblem,
            canReadScreen: true,
            canHoldShortcut: true,
            intelOnApple,
            fromStore: store.fromStore ?? false,
          };
        case "settings_get":
          return document;
        case "settings_save": {
          const next = (args as { document: SettingsDocument }).document;
          document = { ...next, revision: document.revision + 1 };
          // A reload is the next opening of the window.
          sessionStorage.setItem(PRO_CARD, next.settings.proCard);
          return document;
        }
        case "login_blocked":
          return store.loginBlocked ?? false;
        case "status_get":
          return status;
        case "dismiss_notice":
          status = { ...status, notice: null };
          changed("status");
          return null;
        case "models_list":
          return models;
        case "model_download":
          void download(id);
          return null;
        case "model_cancel":
        case "model_remove":
          setModel(id, { kind: "available", error: null });
          return null;
        case "voices_list":
          return VOICES;
        case "devices_list":
          return DEVICES;
        case "files_list":
          return files;
        case "files_pick":
          addFiles([
            "Entrevista com a Marina.mp3",
            "contrato.pdf",
            "aula 3.mp4",
          ]);
          return null;
        case "files_add":
          addFiles(
            (args as { paths: string[] }).paths.map(
              (path) => path.split("/").at(-1) ?? path,
            ),
          );
          return null;
        case "files_cancel":
          setFile((args as { id: number }).id, null);
          return null;
        case "history_list":
          return page(history, (args as { query: HistoryQuery }).query);
        case "history_favorite":
          history = history.map((entry) =>
            entry.id === id ? { ...entry, favorite: !entry.favorite } : entry,
          );
          changed("history");
          return null;
        case "assistant_texts":
          return texts((args as { language: Language }).language);
        case "assistant_key":
          return key ? { kind: "saved", end: "x7Qa" } : { kind: "missing" };
        case "assistant_set_key":
          key = (args as { key: string }).key;
          return null;
        case "assistant_models":
          return new Promise((resolve, reject) =>
            setTimeout(
              () =>
                key === "wrong"
                  ? reject({ code: "assistant_bad_key", params: {} })
                  : resolve([
                      "gpt-6.1-terra",
                      "gpt-6-luna",
                      "gpt-5.4-mini",
                      "whisper-1",
                    ]),
              400,
            ),
          );
        case "assistant_try":
          return new Promise((resolve) =>
            setTimeout(
              () =>
                resolve(
                  (args as { wanted: string }).wanted === "reading"
                    ? "Cereais e derivados.\n\nNúmero do alimento: um. Descrição do alimento: arroz integral cozido. Umidade: setenta vírgula um por cento. Energia: cento e vinte e quatro quilocalorias, quinhentos e dezessete quilojoules. Proteína: dois vírgula seis gramas.\n\nNúmero do alimento: dois. Descrição do alimento: arroz integral cru. Umidade: doze vírgula dois por cento. Energia: trezentas e sessenta quilocalorias, mil quinhentos e cinco quilojoules. Proteína: sete vírgula três gramas.\n\nNúmero do alimento: três. Descrição do alimento: arroz tipo um cozido. Umidade: sessenta e nove vírgula um por cento. Energia: cento e vinte e oito quilocalorias, quinhentos e trinta e sete quilojoules. Proteína: dois vírgula cinco gramas."
                    : "Oi, Ana. Você pode entregar as cadeiras na sexta de manhã? Vou estar em casa até as 11h.",
                ),
              400,
            ),
          );
        case "text_preview":
          say((args as { text: string }).text);
          return new Promise((resolve) => setTimeout(resolve, 100));
        case "preview_end":
          return said;
        case "preview_stop":
          hush();
          return null;
        case "update_state":
          return update;
        case "update_check":
          update = { kind: "available", version: "1.0.1", byHand: false };
          changed("update");
          return null;
        case "feedback_context":
          return FEEDBACK;
        case "feedback_send":
        case "waitlist_join":
          return "sent";
        case "history_text":
          return history.find((entry) => entry.id === id)?.text ?? null;
        case "history_heard":
          return "é remarcar a reunião de quinta pra sexta de manhã hum no mesmo horário";
        case "history_track":
          return trackOf(id);
        case "history_play":
          playback = {
            id,
            from: (args as { at: number }).at,
            since: Date.now(),
          };
          changed("playback");
          return null;
        case "history_pause": {
          const { paused } = args as { paused: boolean };
          const now = playbackNow();
          playback = now && {
            id: now.id,
            from: now.at,
            since: paused ? null : Date.now(),
          };
          changed("playback");
          return null;
        }
        case "history_stop":
          playback = null;
          changed("playback");
          return null;
        case "history_playback":
          return playbackNow();
        case "history_remove":
          history = history.filter((entry) => entry.id !== id);
          changed("history");
          return null;
        case "history_clear":
          history = [];
          changed("history");
          return null;
        default:
          return null;
      }
    },
    { shouldMockEvents: true },
  );
}

const READING = "Rewrite the text the way a person would read it aloud.";
const READING_PT = "Reescreva o texto como uma pessoa leria em voz alta.";

const isPortuguese = (language: Language) =>
  language === "pt-BR" ||
  (language === "system" && navigator.language.startsWith("pt"));

const texts = (language: Language): AssistantTexts => ({
  reading: isPortuguese(language) ? READING_PT : READING,
  everyReading: [READING, READING_PT],
  dictation: isPortuguese(language)
    ? [
        { id: "clean", instructions: "Corrija a ortografia e a pontuação." },
        {
          id: "formal",
          instructions: "Reescreva como mensagem profissional.",
        },
        { id: "summary", instructions: "Organize em tópicos curtos." },
        { id: "english", instructions: "Traduza para um inglês natural." },
      ]
    : [
        {
          id: "clean",
          instructions: "Fix the spelling and the punctuation.",
        },
        {
          id: "formal",
          instructions: "Rewrite it as a professional message.",
        },
        { id: "summary", instructions: "Turn it into short topics." },
        { id: "english", instructions: "Translate it into natural English." },
      ],
});

const FEEDBACK: FeedbackContext = {
  version: "0.0.0",
  system: "macOS 27.3 (aarch64)",
  errors: [{ code: "speech_failed.engine_failed", at: "2026-01-05T12:00:00Z" }],
};

const PAGE = 20;

function page(all: HistoryEntry[], query: HistoryQuery): HistoryPage {
  const search = (query.search ?? "").toLowerCase();
  const found = all.filter(
    (entry) =>
      (!query.kind || entry.kind === query.kind) &&
      (!query.favorites || entry.favorite) &&
      entry.text.toLowerCase().includes(search),
  );
  const start = Number(query.after ?? 0);
  const end = start + PAGE;
  return {
    entries: found.slice(start, end),
    next: end < found.length ? String(end) : null,
  };
}

const WORD_MS = 400;

function track(text: string): HistoryTrack {
  const words = [...text.matchAll(/\S+/g)].map((word, index) => ({
    start: word.index,
    end: word.index + word[0].length,
    at: index * WORD_MS,
  }));
  return { text, words, duration: words.length * WORD_MS };
}

function model(
  id: string,
  kind: Model["kind"],
  name: string,
  languages: string[],
): Model {
  return {
    id,
    kind,
    name,
    languages,
    sizeMb: { transcription: 1650, voices: 320, pictures: 13 }[kind],
    license: "Apache-2.0",
    credit: `${name}, by its authors.`,
    recommended: true,
    state: { kind: "available", error: null },
  };
}

const VOICES: Voice[] = [
  {
    id: "apple:luciana",
    name: "Luciana",
    language: "pt-BR",
    source: null,
    automatic: true,
  },
  {
    id: "apple:joana",
    name: "Joana",
    language: "pt-PT",
    source: null,
    automatic: false,
  },
  {
    id: "apple:samantha",
    name: "Samantha",
    language: "en-US",
    source: null,
    automatic: false,
  },
  {
    id: "kokoro:heart",
    name: "Heart",
    language: "en-US",
    source: "Kokoro",
    automatic: true,
  },
  {
    id: "apple:monica",
    name: "Mónica",
    language: "es-ES",
    source: null,
    automatic: true,
  },
];

const DEVICES: Devices = {
  inputs: [{ id: "in-1", name: "Built-in Microphone" }],
  outputs: [{ id: "out-1", name: "Built-in Speakers" }],
};

const SAMPLES = [
  "A leitura em voz alta ajuda a revisar um texto antes de publicar.",
  "Reading aloud helps you catch what the eye skips.",
  "Remarcar a reunião de quinta para sexta de manhã, no mesmo horário.",
];
