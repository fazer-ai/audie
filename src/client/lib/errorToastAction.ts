import type { ToastAction } from "@/client/components/Toast";

// NOTE: #1113. Where the action of an error toast raised without one of its own comes from. The bug
// report suggestion registers itself here (reportSuggestion.ts) instead of being imported by the
// toast, so a screen with a toast and no server does not carry the bug reports. One source at a time.
type ErrorActionSource = () => ToastAction | null;

let source: ErrorActionSource | null = null;

export function claimErrorAction(): ToastAction | null {
  return source?.() ?? null;
}

export function registerErrorActionSource(next: ErrorActionSource): () => void {
  source = next;
  return () => {
    if (source === next) source = null;
  };
}
