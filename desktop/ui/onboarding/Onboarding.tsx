import type { ComponentType } from "react";
import type { OnboardingStep } from "@/desktop/bindings.gen";
import { useBackend } from "@/desktop/lib/backend";
import { needsOf } from "@/desktop/lib/needs";
import { DownloadsStep } from "./DownloadsStep";
import type { Steps } from "./Page";
import { PermissionsStep } from "./PermissionsStep";
import { ReadyStep } from "./ReadyStep";
import { TryDictationStep } from "./TryDictationStep";
import { TryReadingStep } from "./TryReadingStep";
import { WelcomeStep } from "./WelcomeStep";

type Shown = Exclude<OnboardingStep, "finished">;

const PAGES: Record<Shown, ComponentType<{ steps: Steps }>> = {
  welcome: WelcomeStep,
  downloads: DownloadsStep,
  permissions: PermissionsStep,
  tryReading: TryReadingStep,
  tryDictation: TryDictationStep,
  ready: ReadyStep,
};

// From the first opening to using the app, one thing at a time. Rust keeps the step: the window closes
// and opens again on the way, when the person goes to the settings of the system.
export function Onboarding({ step }: { step: Shown }) {
  const { info, settings, status, change } = useBackend();
  const { reading, dictation } = settings.onboarding;
  const needs = needsOf(info.platform, status.permissions, {
    reading,
    dictation,
  });
  const path: Shown[] = ["welcome", "downloads"];
  if (needs.length > 0) path.push("permissions");
  if (reading) path.push("tryReading");
  if (dictation) path.push("tryDictation");
  path.push("ready");
  const at = Math.max(0, path.indexOf(step));
  const goTo = (step: OnboardingStep) =>
    void change((s) => ({ ...s, onboarding: { ...s.onboarding, step } }));
  const previous = path[at - 1];
  const Step = PAGES[step];
  return (
    <Step
      key={step}
      steps={{
        at,
        count: path.length,
        onBack: previous && (() => goTo(previous)),
        onNext: () => goTo(path[at + 1] ?? "finished"),
        onLeave: () => goTo("finished"),
      }}
    />
  );
}
