import { useEffect } from "react";

// NOTE: #968, #1090. A browser drops the focus of a control that becomes disabled (a
// `<Button loading>`) to the body, outside the dialog, where Tab only finds the focus guards. While
// the control is away the focus waits on the dialog, and it goes back to the control if that one
// returns. Someone who moved it to another control meanwhile keeps it there.
export function useBusyFocus(dialog: HTMLElement | null) {
  useEffect(() => {
    if (!dialog) return;
    let last: HTMLElement | null = null;
    let waiting: HTMLElement | null = null;
    let restored: HTMLElement | null = null;
    const usable = (control: HTMLElement) =>
      dialog.contains(control) && !control.matches(":disabled");

    const focused = (e: FocusEvent) => {
      const target = e.target as HTMLElement;
      if (target !== dialog) {
        last = target;
        waiting = null;
        return;
      }
      // NOTE: Radix puts the focus on the dialog too, when a node is removed while nobody has it.
      if (last && !usable(last)) waiting = last;
      last = null;
    };

    const changed = () => {
      // NOTE: the exit animation keeps a closed dialog on the page, and the focus is already going
      // back to what opened it.
      if (dialog.dataset.state === "closed") return;
      const active = document.activeElement;
      const lost =
        !active ||
        active === document.body ||
        active === dialog ||
        active === last;
      if (!lost) return;
      if (last && !usable(last)) {
        // NOTE: `focused` runs inside this call and turns `last` into `waiting`.
        dialog.focus({ preventScroll: true });
      }
      if (!waiting) return;
      if (usable(waiting)) {
        restored = waiting;
        waiting.focus();
      } else if (!dialog.contains(waiting)) {
        waiting = null;
      }
    };

    // NOTE: #968. A key still held from the press that started the request repeats on the control
    // that got the focus back, and would send it again.
    const ignoreHeldKey = (e: KeyboardEvent) => {
      if (!e.repeat) restored = null;
      else if (e.target === restored && (e.key === "Enter" || e.key === " "))
        e.preventDefault();
    };

    const active = document.activeElement;
    if (active instanceof HTMLElement && active !== dialog) {
      last = dialog.contains(active) ? active : null;
    }
    const observer = new MutationObserver(changed);
    observer.observe(dialog, {
      subtree: true,
      childList: true,
      attributeFilter: ["disabled"],
    });
    dialog.addEventListener("focusin", focused);
    dialog.addEventListener("keydown", ignoreHeldKey, true);
    return () => {
      observer.disconnect();
      dialog.removeEventListener("focusin", focused);
      dialog.removeEventListener("keydown", ignoreHeldKey, true);
    };
  }, [dialog]);
}
