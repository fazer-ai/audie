import type {
  Access,
  AppInfo,
  PermissionKind,
  Permissions,
} from "@/desktop/bindings.gen";

export type Uses = { reading: boolean; dictation: boolean };

const MISSING: Access[] = ["notAsked", "denied", "limited"];

export const isMissing = (access: Access) => MISSING.includes(access);

// What the system has to allow for each use, without what this system does not ask for.
export function needsOf(
  platform: string,
  permissions: Permissions,
  { reading, dictation }: Uses,
): PermissionKind[] {
  const needs: PermissionKind[] = [];
  if (dictation) needs.push("microphone");
  // Ubuntu shows the selection to every app: it only asks to type.
  if (dictation || (reading && platform !== "linux")) {
    needs.push("accessibility");
  }
  needs.push("shortcuts", "support");
  return needs.filter((kind) => permissions[kind] !== "notNeeded");
}

// The bar and the highlight go up in the same kind of window, which Ubuntu 26.04 cannot show yet.
export const barWorks = (info: Pick<AppInfo, "highlightProblem">) =>
  info.highlightProblem !== "no_overlay_window";
