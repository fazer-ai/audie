import { createContext, useContext, useEffect, useId } from "react";

// NOTE: #1113. What a form or a modal needs from the unsaved-changes guard, apart from the provider
// that implements it (components/NavGuard.tsx), which uses the router: <Modal> asks this on every
// screen, including one with no routes, and without a provider both hooks do nothing.
export interface NavGuardContextValue {
  report: (id: string, dirty: boolean) => void;
  confirmLeave: (run: () => void) => void;
}

export const NavGuardContext = createContext<NavGuardContextValue | null>(null);

// NOTE: registers a page form's dirty state with the provider. Returns whether
// a provider is present, so a caller can tell the in-app guard is in place.
export function usePageNavGuard(dirty: boolean): boolean {
  const ctx = useContext(NavGuardContext);
  const id = useId();
  useEffect(() => {
    ctx?.report(id, dirty);
  }, [ctx, id, dirty]);
  useEffect(() => () => ctx?.report(id, false), [ctx, id]);
  return ctx !== null;
}

const runNow = (run: () => void) => run();

// NOTE: wrap any state-losing action that is not a plain link click (a
// `navigate()` call, a sign out) so a dirty page form gets its question
// first. Outside a NavGuardProvider it runs immediately.
export function useConfirmLeave(): (run: () => void) => void {
  return useContext(NavGuardContext)?.confirmLeave ?? runNow;
}
