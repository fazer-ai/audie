import * as ToastPrimitive from "@radix-ui/react-toast";
import { AlertCircle, CheckCircle, Info, X, XCircle } from "lucide-react";
import {
  createContext,
  type ReactNode,
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
} from "react";
import { useTranslation } from "react-i18next";
import { claimErrorAction } from "@/client/lib/errorToastAction";
import { cn } from "@/client/lib/utils";

type ToastType = "success" | "error" | "warning" | "info";

// NOTE: A message that is translated when the toast renders rather than when it is raised, so a
// language switch while it is on screen re-translates it. Plain strings are fine for the ordinary
// five-second toast; a persistent one (the update prompt) should pass this. Keep the key
// extractable with a magic comment at the call site (docs/i18n.md), as ServiceWorkerUpdater does.
export interface TranslatableText {
  key: string;
  defaultValue: string;
}

export type ToastText = string | TranslatableText;

// NOTE: One button. Radix announces `label` to screen readers along with the text, since a toast can
// vanish before keyboard focus gets there. `primary` is for the action the toast asks for
// (Reload); a way out or an extra (Undo, Report problem) keeps the quiet default.
export interface ToastAction {
  label: ToastText;
  onClick: () => void;
  variant?: "primary" | "secondary";
}

export interface ToastOptions {
  // NOTE: What to do about it, under the message and quieter than it, when one sentence is not enough.
  description?: ToastText;
  action?: ToastAction;
  // NOTE: the error toast's own action, given up to the suggestion to report the failure when there is
  // one (#551), since a toast has room for one button.
  fallbackAction?: ToastAction;
  // NOTE: Stays until dismissed or until its action runs, for a toast the user has to act on.
  persistent?: boolean;
  // NOTE: Shown beside an open toast with the same text instead of replacing it (#380).
  stack?: boolean;
}

interface ToastItem {
  internalId: string;
  id?: string;
  message: ToastText;
  description?: ToastText;
  type: ToastType;
  open: boolean;
  action?: ToastAction;
  // NOTE: the action is the report suggestion the provider attached (#551), not the caller's.
  suggested?: boolean;
  persistent?: boolean;
}

// NOTE: A toast raised again while open replaces it and restarts its timer, so a button clicked
// five times shows one toast (#380). Without an `id` the slot is the type, the message and the
// description (the string, or a TranslatableText's key), so a failure with another reason shows
// beside the first (#1103); an `id` names the slot instead, for a toast whose text changes. A toast
// with an action never takes the derived slot, since two Undo toasts with one message undo two
// different things: the types make the caller pass an `id` or `stack: true`.
// A control that stays on screen (a copy button) confirms on itself, not in a toast; a toast fits
// when the control that triggered it is gone, such as a menu item.
interface ShowToast {
  (
    message: ToastText,
    type?: ToastType,
    id?: string,
    options?: Omit<ToastOptions, "action"> & { action?: never },
  ): void;
  (
    message: ToastText,
    type: ToastType,
    id: string,
    options?: Omit<ToastOptions, "stack">,
  ): void;
  (
    message: ToastText,
    type: ToastType,
    id: undefined,
    options: ToastOptions & { action: ToastAction; stack: true },
  ): void;
}

interface ToastContextValue {
  showToast: ShowToast;
}

function slotOf(
  message: ToastText,
  type: ToastType,
  id: string | undefined,
  options: ToastOptions,
): string | undefined {
  if (id) return id;
  if (options.action || options.stack) return undefined;
  // NOTE: a key goes in an array, so it never equals a plain text spelled the same.
  const texts = [message, options.description].map((text) =>
    typeof text === "object" ? [text.key] : text,
  );
  return `auto:${type}:${JSON.stringify(texts)}`;
}

const ToastContext = createContext<ToastContextValue | null>(null);

export function useToast() {
  const context = useContext(ToastContext);
  if (!context) {
    throw new Error("useToast must be used within ToastProvider");
  }
  return context;
}

// NOTE: long enough to read the whole text, and longer with an action, which also has to be reached.
// Radix pauses the count while the pointer or the focus is on the toasts.
const TOAST_DURATION = 5000;
const ACTION_TOAST_DURATION = 10_000;
const READ_AT_A_GLANCE = 60;

export function toastDuration(text: string, hasAction: boolean): number {
  if (hasAction) return ACTION_TOAST_DURATION;
  const extra = Math.max(0, text.length - READ_AT_A_GLANCE) * 60;
  return Math.min(TOAST_DURATION + extra, ACTION_TOAST_DURATION);
}

const icons: Record<ToastType, ReactNode> = {
  success: <CheckCircle className="h-4 w-4" aria-hidden="true" />,
  error: <XCircle className="h-4 w-4" aria-hidden="true" />,
  warning: <AlertCircle className="h-4 w-4" aria-hidden="true" />,
  info: <Info className="h-4 w-4" aria-hidden="true" />,
};

const iconStyles: Record<ToastType, string> = {
  success: "text-success",
  error: "text-error",
  warning: "text-warning",
  info: "text-accent",
};

// NOTE: Radix announces the texts of a toast one after the other with nothing between them, so
// "Report discarded" and "Undo" were read as "Report discardedUndo" (#1084). This is what goes after a
// text: a period, or only the space when it already ends a sentence.
function sentenceBreak(text: string): string {
  return /[.!?…:;]$/.test(text.trimEnd()) ? " " : ". ";
}

function generateInternalId(): string {
  // NOTE: randomUUID requires secure context (HTTPS / localhost). Fall back to Math.random for plain HTTP.
  if (
    typeof crypto !== "undefined" &&
    typeof crypto.randomUUID === "function"
  ) {
    return crypto.randomUUID();
  }
  return Math.random().toString(36).slice(2);
}

function ToastItemView({
  toast,
  onOpenChange,
}: {
  toast: ToastItem;
  onOpenChange: (open: boolean) => void;
}) {
  const { t } = useTranslation();
  const assertive = toast.type === "error" || toast.type === "warning";
  const resolve = (text: ToastText) =>
    // biome-ignore lint/plugin/no-dynamic-i18n-key: keys come from TranslatableText, extracted via magic comments at each call site
    typeof text === "string" ? text : t(text.key, text.defaultValue);

  const message = resolve(toast.message);
  const description = toast.description && resolve(toast.description);
  // NOTE: a text with its own line breaks has several lines however short each one is, so its width
  // alone would leave the action beside the first of them.
  const brokenByHand = [message, description].some((text) =>
    text?.trim().includes("\n"),
  );
  // NOTE: Radix keeps the button clickable through the exit animation. The action runs once (#1084)
  // and never after a swipe that dismissed the toast, but a tap just as the time ran out still counts.
  const spentRef = useRef(false);

  return (
    <ToastPrimitive.Root
      open={toast.open}
      onOpenChange={onOpenChange}
      onSwipeEnd={() => {
        spentRef.current = true;
      }}
      type={assertive ? "foreground" : "background"}
      duration={
        toast.persistent
          ? Number.POSITIVE_INFINITY
          : toastDuration(
              description ? `${message} ${description}` : message,
              !!toast.action,
            )
      }
      // NOTE: Radix sets `none` on a toast that was open before a modal, so its Dismiss would reach the
      // backdrop and close the dialog instead (#1040).
      style={{ pointerEvents: "auto" }}
      className={cn(
        // NOTE: items-start (not items-center) so the icon stays on the first line of a
        // multi-line message instead of floating in the vertical middle, and
        // whitespace-pre-line on the title so a "\n" in the message survives.
        // NOTE: the type is carried by the icon alone. A colored border around
        // the whole card competed with the message and read as an error state
        // even for a success.
        "border-border-hover bg-bg-secondary flex items-start gap-2.5 rounded-lg border py-2 pr-2 pl-3 shadow-lg",
        "data-[state=open]:slide-in-from-right-full data-[state=open]:animate-in",
        "data-[state=closed]:fade-out-0 data-[state=closed]:slide-out-to-right-full data-[state=closed]:animate-out",
        "data-[swipe=end]:slide-out-to-right-full data-[swipe=end]:animate-out data-[swipe=cancel]:translate-x-0 data-[swipe=cancel]:transition-transform data-[swipe=move]:translate-x-[var(--radix-toast-swipe-move-x)]",
      )}
    >
      {/* NOTE: the icon, the first line of the text, the action and the close button each sit in a
          box as tall as the action (h-7), so they share one center line whatever the density and
          however many lines the message wraps to. */}
      <span
        className={cn(iconStyles[toast.type], "flex h-7 shrink-0 items-center")}
      >
        {icons[toast.type]}
      </span>
      {/* NOTE: the text asks for its one-line width, so the action sits beside it while both fit on
          one line and wraps under it otherwise, never narrowing it (#1084). */}
      <div className="flex min-w-0 flex-1 flex-wrap items-start gap-x-3 gap-y-1">
        <div
          className={cn(
            "min-w-0 flex-auto py-[calc((--spacing(7)-1lh)/2)] text-sm leading-snug wrap-anywhere whitespace-pre-line",
            { "basis-full": brokenByHand },
          )}
        >
          <ToastPrimitive.Title className="text-text-primary">
            {message}
            {description && (
              // NOTE: only announced. The attributes are how Radix's own Action hands over its
              // `altText`, and nothing shows on screen.
              <span
                data-radix-toast-announce-exclude=""
                data-radix-toast-announce-alt={sentenceBreak(message)}
              />
            )}
          </ToastPrimitive.Title>
          {description && (
            <ToastPrimitive.Description className="text-text-secondary mt-0.5">
              {description}
            </ToastPrimitive.Description>
          )}
        </div>
        {toast.action && (
          <ToastPrimitive.Action
            altText={
              sentenceBreak(description || message) +
              resolve(toast.action.label)
            }
            // NOTE: Radix does not close the toast on a click that dragged a few pixels, so the close
            // is ours (#1111).
            onClick={() => {
              if (spentRef.current) return;
              toast.action?.onClick();
              spentRef.current = true;
              onOpenChange(false);
            }}
            className={cn(
              "min-h-7 max-w-full rounded-md px-2.5 py-1 text-xs font-medium wrap-anywhere transition-colors",
              toast.action.variant === "primary"
                ? "bg-accent-solid text-accent-foreground hover:bg-accent-solid-hover"
                : "border-border-hover bg-bg-tertiary text-text-primary hover:bg-bg-hover border",
            )}
          >
            {resolve(toast.action.label)}
          </ToastPrimitive.Action>
        )}
      </div>
      <span className="flex h-7 shrink-0 items-center">
        <ToastPrimitive.Close
          // t('common.dismiss', 'Dismiss')
          aria-label={t("common.dismiss", "Dismiss")}
          className="text-text-muted hover:bg-bg-hover hover:text-text-primary shrink-0 rounded-md p-1 transition-colors"
        >
          <X className="h-4 w-4" aria-hidden="true" />
        </ToastPrimitive.Close>
      </span>
    </ToastPrimitive.Root>
  );
}

export function ToastProvider({ children }: { children: ReactNode }) {
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const pendingTimeoutsRef = useRef<Set<number>>(new Set());

  useEffect(() => {
    const timeouts = pendingTimeoutsRef.current;
    return () => {
      for (const id of timeouts) {
        window.clearTimeout(id);
      }
      timeouts.clear();
    };
  }, []);

  const handleOpenChange = useCallback((internalId: string, open: boolean) => {
    if (open) return;
    setToasts((prev) =>
      prev.map((t) =>
        t.internalId === internalId ? { ...t, open: false } : t,
      ),
    );
    const timeoutId = window.setTimeout(() => {
      pendingTimeoutsRef.current.delete(timeoutId);
      setToasts((prev) => prev.filter((t) => t.internalId !== internalId));
    }, 200);
    pendingTimeoutsRef.current.add(timeoutId);
  }, []);

  const showToast: ShowToast = useCallback(
    (
      message: ToastText,
      type: ToastType = "info",
      explicitId?: string,
      requested: ToastOptions = {},
    ) => {
      // NOTE: the error toast a page raises for a mutation the server answered with 500 carries
      // the suggestion to report it (#551, reportSuggestion.ts), instead of a second toast.
      const suggestion =
        type === "error" && !requested.action ? claimErrorAction() : null;
      const options = {
        ...requested,
        action: suggestion ?? requested.action ?? requested.fallbackAction,
      };
      // NOTE: the slot is the caller's, as if no action were attached: a retry of the same failed
      // save collapses into the toast that carries the suggestion instead of stacking beside it,
      // and keeps its action (the retry's own suggestion is already spent by fingerprint).
      const id = slotOf(message, type, explicitId, requested);
      // NOTE: dedupe must be atomic against the latest state so back-to-back
      // calls in the same tick still collapse to a single toast. Using the
      // functional setState updater avoids a stale mirror via useRef.
      setToasts((prev) => {
        if (id) {
          const existing = prev.find((t) => t.id === id && t.open);
          if (existing) {
            // NOTE: regenerate internalId so the ToastPrimitive.Root remounts
            // (internalId is the React key) and Radix's auto-dismiss timer
            // resets. Without this, a keyed replacement near the 5s expiry
            // would disappear almost immediately.
            return prev.map((t) =>
              t.internalId === existing.internalId
                ? {
                    ...t,
                    internalId: generateInternalId(),
                    message,
                    description: options.description,
                    type,
                    action:
                      options.action ??
                      (t.suggested && type === "error" ? t.action : undefined),
                    suggested:
                      !!suggestion ||
                      (!requested.action && t.suggested && type === "error"),
                    persistent: options.persistent,
                    open: true,
                  }
                : t,
            );
          }
        }

        return [
          ...prev,
          {
            internalId: generateInternalId(),
            id,
            message,
            description: options.description,
            type,
            action: options.action,
            suggested: !!suggestion,
            persistent: options.persistent,
            open: true,
          },
        ];
      });
    },
    [],
  );

  return (
    <ToastContext.Provider value={{ showToast }}>
      <ToastPrimitive.Provider
        duration={TOAST_DURATION}
        swipeDirection="right"
        // NOTE: Radix dismisses past this distance, not at it, so 50 px is the first that does.
        swipeThreshold={49}
      >
        {children}
        {toasts.map((toast) => (
          <ToastItemView
            key={toast.internalId}
            toast={toast}
            onOpenChange={(open) => handleOpenChange(toast.internalId, open)}
          />
        ))}
        <ToastPrimitive.Viewport className="fixed right-0 bottom-0 z-(--z-toast) flex w-full flex-col gap-2 p-4 pr-[calc(--spacing(4)+env(safe-area-inset-right))] pb-[calc(--spacing(4)+env(safe-area-inset-bottom))] outline-none min-[30rem]:max-w-[26rem]" />
      </ToastPrimitive.Provider>
    </ToastContext.Provider>
  );
}
