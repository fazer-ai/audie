import { FileAudio } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { commands, tauriEvents } from "@/desktop/bindings.gen";
import { useNavigate } from "@/desktop/lib/navigation";
import { useAction } from "@/desktop/lib/useAction";

// Files dropped anywhere on the window go to the history, where the person sees them become text.
export function FileDrop() {
  const { t } = useTranslation();
  const { run } = useAction();
  const goTo = useNavigate();
  const [isOver, setIsOver] = useState(false);
  const drop = (paths: string[]) => {
    setIsOver(false);
    // A text that is dragged has none.
    if (paths.length === 0) return;
    goTo("history");
    void run(() => commands.filesAdd(paths));
  };
  const onDrop = useRef(drop);
  onDrop.current = drop;
  useEffect(() => {
    const listening = [
      tauriEvents.dragEnter.listen(({ payload }) =>
        setIsOver(payload.paths.length > 0),
      ),
      tauriEvents.dragLeave.listen(() => setIsOver(false)),
      tauriEvents.dragDrop.listen(({ payload }) =>
        onDrop.current(payload.paths),
      ),
    ];
    return () => {
      for (const one of listening) void one.then((stop) => stop());
    };
  }, []);
  if (!isOver) return null;
  return (
    <div
      aria-hidden="true"
      className="bg-bg-primary pointer-events-none fixed inset-0 z-(--z-modal) p-4"
    >
      <div className="border-accent-solid text-text-primary flex h-full flex-col items-center justify-center gap-3 rounded-lg border-2 border-dashed text-lg font-medium">
        <FileAudio className="size-8" />
        {t("desktop.files.drop", "Drop here to transcribe")}
      </div>
    </div>
  );
}
