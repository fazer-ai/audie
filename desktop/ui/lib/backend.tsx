import {
  createContext,
  type ReactNode,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { useToast } from "@/client/components/Toast";
import {
  type AppInfo,
  type AppStatus_Serialize as AppStatus,
  commands,
  events,
  type Settings_Serialize as Settings,
  type SettingsDocument_Serialize as SettingsDocument,
} from "@/desktop/bindings.gen";
import { errorText, toAppError } from "./errors";

export type { AppInfo, AppStatus, Settings };

interface Backend {
  info: AppInfo;
  settings: Settings;
  status: AppStatus;
  // Changes the settings as they are now, and says in a toast when it could not.
  change: (edit: (settings: Settings) => Settings) => Promise<void>;
}

const BackendContext = createContext<Backend | null>(null);

export function useBackend(): Backend {
  const backend = useContext(BackendContext);
  if (!backend)
    throw new Error("useBackend must be used within BackendProvider");
  return backend;
}

// Rust owns the state. The window keeps a copy, fetched again whenever Rust says it changed.
export function BackendProvider({ children }: { children: ReactNode }) {
  const { showToast } = useToast();
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [document, setDocument] = useState<SettingsDocument | null>(null);
  const [status, setStatus] = useState<AppStatus | null>(null);
  const latest = useRef<SettingsDocument | null>(null);
  // Saves run one at a time: two at once would carry the same revision, and the second be refused.
  const saving = useRef<Promise<void>>(Promise.resolve());

  const keep = useCallback((next: SettingsDocument) => {
    if (latest.current && next.revision < latest.current.revision) return;
    latest.current = next;
    setDocument(next);
  }, []);

  useEffect(() => {
    let isOpen = true;
    const load = {
      settings: () => commands.settingsGet().then((d) => isOpen && keep(d)),
      status: () => commands.statusGet().then((s) => isOpen && setStatus(s)),
    };
    // Listening before the first fetch, so a change in between is not lost.
    const listening = events.changed.listen(({ payload }) => {
      if (payload.topic === "settings") void load.settings();
      if (payload.topic === "status") void load.status();
    });
    void listening.then(() => {
      void load.settings();
      void load.status();
      void commands.appInfo().then((i) => isOpen && setInfo(i));
    });
    return () => {
      isOpen = false;
      void listening.then((stop) => stop());
    };
  }, [keep]);

  const change = useCallback(
    (edit: (settings: Settings) => Settings) => {
      const save = async () => {
        for (const isLastTry of [false, true]) {
          const current = latest.current;
          if (!current) return;
          try {
            keep(
              await commands.settingsSave({
                revision: current.revision,
                settings: edit(current.settings),
              }),
            );
            return;
          } catch (thrown) {
            const error = toAppError(thrown);
            if (error.code === "settings_changed" && !isLastTry) {
              keep(await commands.settingsGet());
              continue;
            }
            showToast(errorText(error), "error");
            return;
          }
        }
      };
      saving.current = saving.current.then(save, save);
      return saving.current;
    },
    [keep, showToast],
  );

  const backend = useMemo(
    () =>
      info && document && status
        ? { info, settings: document.settings, status, change }
        : null,
    [info, document, status, change],
  );
  if (!backend) return null;
  return (
    <BackendContext.Provider value={backend}>
      {children}
    </BackendContext.Provider>
  );
}
