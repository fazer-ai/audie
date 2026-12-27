import { cn } from "@/client/lib/utils";
import { useFormFieldContext } from "./FormFieldContext";
import { Tooltip } from "./Tooltip";

interface SwitchProps {
  checked: boolean;
  onCheckedChange: (checked: boolean) => void;
  disabled?: boolean;
  // NOTE: #1104. Why the switch cannot be used here, shown on hover and on focus. It stays in the tab
  // order (`aria-disabled`, not `disabled`), or the keyboard would never reach the reason. A phone has
  // no hover, so the screen also says it in words.
  unavailable?: string;
  id?: string;
  "aria-label"?: string;
  "aria-labelledby"?: string;
}

// NOTE: an on/off toggle as a <button role="switch">, not a checkbox. It needs an
// accessible name: pass `aria-label`, or `id` plus a <label htmlFor> (which is
// what <SwitchField> does — a button IS a labelable element, so the label's click
// forwards to it). The pointer cursor comes from the global `button` rule in
// public/index.css; never add `cursor-pointer` here.
export function Switch({
  checked,
  onCheckedChange,
  disabled,
  unavailable,
  id,
  ...aria
}: SwitchProps) {
  // NOTE: a <FormField> with `help` or `action` points its title at this id.
  const field = useFormFieldContext();
  const button = (
    <button
      type="button"
      role="switch"
      id={id ?? field?.controlId}
      aria-checked={checked}
      aria-label={aria["aria-label"]}
      aria-labelledby={aria["aria-labelledby"]}
      disabled={disabled}
      aria-disabled={unavailable ? true : undefined}
      onClick={() => {
        if (!unavailable) onCheckedChange(!checked);
      }}
      className={cn(
        // NOTE: the TRACK is 20px tall; the ELEMENT is 24px, the minimum touch
        // target of WCAG 2.5.8, measured by its own rect. The track is the
        // `before` pill inset 2px top and bottom, carrying the fill and the focus
        // ring; `-my-0.5` hands those 2px back, so the layout still sees 36x20.
        "focus-visible:before:ring-border-focus relative -my-0.5 inline-flex h-6 w-9 shrink-0 items-center before:absolute before:inset-x-0 before:inset-y-0.5 before:rounded-full before:transition-colors before:content-[''] focus:outline-none focus-visible:before:ring-2 disabled:cursor-not-allowed disabled:opacity-50 aria-disabled:cursor-not-allowed aria-disabled:opacity-50",
        checked ? "before:bg-accent-solid" : "before:bg-bg-hover",
      )}
    >
      <span
        aria-hidden="true"
        className={cn(
          "relative inline-block h-4 w-4 rounded-full shadow transition-transform",
          checked
            ? "bg-accent-foreground translate-x-4"
            : "bg-text-muted translate-x-0.5",
        )}
      />
    </button>
  );
  return unavailable ? (
    <Tooltip content={unavailable}>{button}</Tooltip>
  ) : (
    button
  );
}
