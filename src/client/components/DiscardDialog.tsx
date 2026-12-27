import * as DialogPrimitive from "@radix-ui/react-dialog";
import { useCallback, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useReturnFocus } from "@/client/hooks/useReturnFocus";
import {
  useShortWindowScroll,
  useTabIntoView,
} from "@/client/hooks/useShortWindowDialog";
import { Button } from "./Button";

// NOTE: deliberately NOT built on <Modal>. Every <Modal> renders one of these, so
// a <Modal>-based confirm would render its own confirm, forever. This is a thin
// Radix dialog instead, and it follows the same stacking rule as <Modal>: overlay
// and content both sit at --z-modal and let DOM order decide, which puts it above
// the modal it belongs to because Radix portals it to the end of <body> when it
// opens (see docs/modals.md).
export function DiscardDialog({
  open,
  onKeep,
  onDiscard,
}: {
  open: boolean;
  onKeep: () => void;
  onDiscard: () => void;
}) {
  const { t } = useTranslation();
  const contentRef = useRef<HTMLDivElement>(null);
  const returnFocus = useReturnFocus(open, contentRef);
  const tabIntoView = useTabIntoView();
  const [node, setNode] = useState<HTMLDivElement | null>(null);
  const attach = useCallback((element: HTMLDivElement | null) => {
    contentRef.current = element;
    setNode(element);
  }, []);
  // None of its parts scrolls on its own.
  const regionsRef = useRef<(HTMLElement | null)[]>([]);
  useShortWindowScroll(open ? node : null, regionsRef);

  return (
    <DialogPrimitive.Root
      open={open}
      onOpenChange={(next) => {
        // Esc or an outside click on THIS dialog means "never mind", not
        // "discard": the destructive answer must always be an explicit click.
        if (!next) onKeep();
      }}
    >
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay className="data-[state=closed]:fade-out-0 data-[state=open]:fade-in-0 bg-overlay data-[state=closed]:animate-out data-[state=open]:animate-in fixed inset-0 z-(--z-modal)" />
        <DialogPrimitive.Content
          // NOTE: read by reportSuggestion.ts (#551): no report suggestion while a modal is open.
          data-app-modal=""
          ref={attach}
          onCloseAutoFocus={returnFocus}
          {...tabIntoView}
          // NOTE: #987. On a very short window it scrolls to its answers, as <Modal> does.
          className="data-[state=closed]:fade-out-0 data-[state=closed]:zoom-out-95 data-[state=open]:fade-in-0 data-[state=open]:zoom-in-95 border-border bg-bg-secondary data-[state=closed]:animate-out data-[state=open]:animate-in fixed top-[50dvh] left-1/2 z-(--z-modal) flex max-h-[calc(100dvh-2rem)] w-[calc(100vw-2rem)] max-w-sm -translate-x-1/2 -translate-y-1/2 flex-col rounded-xl border focus:outline-none [@media(max-height:30rem)]:overflow-y-auto"
        >
          <div className="border-border flex shrink-0 items-center justify-between border-b px-6 py-4">
            <DialogPrimitive.Title className="text-text-primary text-xl font-semibold">
              {t("common.discardChanges", "Discard changes?")}
            </DialogPrimitive.Title>
          </div>
          <div className="shrink-0 px-6 py-4">
            {/* NOTE: a <Dialog.Description>, not a loose <p>. It carries the
                consequence of the destructive answer, and only this wires the
                dialog's aria-describedby; as a paragraph a screen reader would
                announce the title alone on open. Radix supplies the id. */}
            <DialogPrimitive.Description className="text-text-secondary text-sm">
              {t(
                "common.discardChangesBody",
                "You have unsaved changes. If you leave now, they will be lost.",
              )}
            </DialogPrimitive.Description>
          </div>
          <div className="border-border flex shrink-0 flex-wrap justify-end gap-2 border-t px-6 py-4">
            <Button variant="secondary" onClick={onKeep}>
              {t("common.keepEditing", "Keep editing")}
            </Button>
            <Button variant="danger" onClick={onDiscard}>
              {t("common.discardChangesConfirm", "Discard")}
            </Button>
          </div>
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}
