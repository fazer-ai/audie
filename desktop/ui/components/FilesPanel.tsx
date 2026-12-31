import { FileAudio, X } from "lucide-react";
import { useRef } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { Tooltip } from "@/client/components/Tooltip";
import { commands, type FileJob } from "@/desktop/bindings.gen";
import { errorText } from "@/desktop/lib/errors";
import { useLive } from "@/desktop/lib/live";
import { useAction } from "@/desktop/lib/useAction";
import { Progress } from "./Progress";

// Where files become text: the button that picks them, and the ones that are not text yet.
export function FilesPanel() {
  const { t } = useTranslation();
  const { run, isRunning } = useAction();
  // Apart from the button, which cannot have the focus while it waits.
  const closing = useAction();
  const files = useLive("files", commands.filesList);
  const pick = useRef<HTMLButtonElement>(null);
  return (
    <section
      aria-label={t("desktop.files.title", "Transcribe audio and video")}
      className="border-border divide-border divide-y rounded-lg border"
    >
      <div className="flex flex-wrap items-center gap-3 px-4 py-3">
        <p className="text-text-secondary min-w-48 flex-1 text-sm">
          {t(
            "desktop.files.hint",
            "Drop files here to save their transcripts in your history.",
          )}
        </p>
        <Button
          ref={pick}
          variant="secondary"
          loading={isRunning}
          onClick={() => void run(() => commands.filesPick())}
        >
          <FileAudio aria-hidden="true" />
          {t("desktop.files.pick", "Choose file")}
        </Button>
      </div>
      {files && files.length > 0 && (
        <ul className="divide-border divide-y">
          {files.map((file) => (
            <Row
              key={file.id}
              file={file}
              onClose={() => {
                // The button that was pressed goes away with the row.
                pick.current?.focus();
                void closing.run(() => commands.filesCancel(file.id));
              }}
            />
          ))}
        </ul>
      )}
    </section>
  );
}

function Row({ file, onClose }: { file: FileJob; onClose: () => void }) {
  const { t } = useTranslation();
  const { name, state } = file;
  const close =
    state.kind === "failed"
      ? t("desktop.files.close", "Close message: {{name}}", { name })
      : t("desktop.files.cancel", "Cancel transcription: {{name}}", { name });
  return (
    <li className="flex items-center gap-3 px-4 py-2">
      <div className="min-w-0 flex-1">
        <p className="text-text-primary truncate text-sm" title={name}>
          {name}
        </p>
        {state.kind === "failed" && (
          <p role="alert" className="text-error text-sm">
            <span className="sr-only">{`${name}: `}</span>
            {errorText(state.error)}
          </p>
        )}
      </div>
      {state.kind === "waiting" && (
        <span className="text-text-muted text-xs">
          {t("desktop.files.waiting", "Queued")}
        </span>
      )}
      {state.kind === "working" && (
        <Progress
          label={name}
          // The first percent comes with the first half a minute of sound.
          percent={state.percent === 0 ? null : state.percent}
          waiting={t("desktop.files.working", "Transcribing")}
        />
      )}
      <Tooltip content={close}>
        <Button variant="ghost" size="sm" aria-label={close} onClick={onClose}>
          <X aria-hidden="true" />
        </Button>
      </Tooltip>
    </li>
  );
}
