import { Bug, Lightbulb } from "lucide-react";
import { type FormEvent, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { FormField } from "@/client/components/FormField";
import { Input } from "@/client/components/Input";
import { SegmentedControl } from "@/client/components/SegmentedControl";
import { SettingsSection } from "@/client/components/SettingsSection";
import { Textarea } from "@/client/components/Textarea";
import { useToast } from "@/client/components/Toast";
import { commands, type FeedbackContext } from "@/desktop/bindings.gen";
import { useBackend } from "@/desktop/lib/backend";
import { useFeedbackDraft } from "@/desktop/lib/feedbackDraft";
import { useAction } from "@/desktop/lib/useAction";

// As much as the hub takes.
const LONGEST = 5000;
// What the hub takes as an address.
const EMAIL =
  /^(?!\.)(?!.*\.\.)[a-z0-9_'+\-.]*[a-z0-9_+-]@([a-z0-9][a-z0-9-]*\.)+[a-z]{2,}$/i;

export function FeedbackScreen() {
  const { t, i18n } = useTranslation();
  const { showToast } = useToast();
  const { run, isRunning } = useAction();
  const { draft, edit, clear } = useFeedbackDraft();
  const [isEmailWrong, setIsEmailWrong] = useState(false);
  const isProblem = draft.kind === "problem";

  const send = async (event: FormEvent) => {
    event.preventDefault();
    const message = draft.message.trim();
    const email = draft.email.trim();
    if (!message || isRunning) return;
    if (email && !EMAIL.test(email)) {
      setIsEmailWrong(true);
      return;
    }
    await run(async () => {
      const outcome = await commands.feedbackSend({
        kind: draft.kind,
        message,
        email: email || null,
        locale: i18n.language,
      });
      clear();
      showToast(
        outcome === "sent"
          ? t("desktop.feedback.sent", "Sent. Thank you!")
          : t(
              "desktop.feedback.waiting",
              "It could not be sent now. audie keeps it and tries again by itself.",
            ),
        outcome === "sent" ? "success" : "info",
      );
    });
  };

  return (
    <form
      noValidate
      onSubmit={(event) => void send(event)}
      className="flex flex-col gap-5"
    >
      <SegmentedControl
        aria-label={t("desktop.feedback.kind", "Kind of feedback")}
        value={draft.kind}
        onChange={(kind) => edit({ kind })}
        options={[
          {
            value: "problem",
            label: t("desktop.feedback.problem", "Problem"),
            icon: Bug,
          },
          {
            value: "suggestion",
            label: t("desktop.feedback.suggestion", "Suggestion"),
            icon: Lightbulb,
          },
        ]}
      />
      <FormField
        label={
          isProblem
            ? t("desktop.feedback.whatHappened", "What happened?")
            : t("desktop.feedback.whatWouldHelp", "What would you like to see?")
        }
      >
        <Textarea
          rows={7}
          maxLength={LONGEST}
          value={draft.message}
          onChange={(event) => edit({ message: event.target.value })}
          placeholder={
            isProblem
              ? t(
                  "desktop.feedback.problemHint",
                  "What you were doing, in which app, and what went wrong.",
                )
              : t(
                  "desktop.feedback.suggestionHint",
                  "What you would like to do, and when it would help.",
                )
          }
        />
      </FormField>
      <FormField
        label={t("desktop.feedback.email", "Your email (optional)")}
        helperText={t("desktop.feedback.emailHint", "If you want an answer.")}
        error={
          isEmailWrong
            ? t("desktop.feedback.emailWrong", "Check the email address.")
            : null
        }
      >
        <Input
          type="email"
          autoComplete="email"
          maxLength={254}
          value={draft.email}
          onChange={(event) => {
            setIsEmailWrong(false);
            edit({ email: event.target.value });
          }}
        />
      </FormField>
      <Along isProblem={isProblem} />
      <div>
        <Button type="submit" disabled={!draft.message.trim() || isRunning}>
          {t("desktop.feedback.send", "Send to fazer.ai")}
        </Button>
      </div>
    </form>
  );
}

// Everything that goes besides what the person writes.
function Along({ isProblem }: { isProblem: boolean }) {
  const { t, i18n } = useTranslation();
  const { notice } = useBackend().status;
  const [context, setContext] = useState<FeedbackContext | null>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new notice may have brought a new failure.
  useEffect(() => {
    let isOpen = true;
    void commands
      .feedbackContext()
      .then((loaded) => isOpen && setContext(loaded));
    return () => {
      isOpen = false;
    };
  }, [notice]);
  if (!context) return null;
  const time = new Intl.DateTimeFormat(i18n.language, {
    dateStyle: "short",
    timeStyle: "short",
  });
  return (
    <SettingsSection
      title={t("desktop.feedback.along", "Goes along with your message")}
      description={t(
        "desktop.feedback.alongHint",
        "Nothing you read or dictate is sent.",
      )}
    >
      <dl className="text-text-secondary grid grid-cols-[auto_1fr] gap-x-6 gap-y-1.5 px-4 py-3 text-sm">
        <dt>{t("desktop.feedback.version", "Version")}</dt>
        <dd className="text-text-primary">{context.version}</dd>
        <dt>{t("desktop.feedback.system", "System")}</dt>
        <dd className="text-text-primary">{context.system}</dd>
        <dt>{t("desktop.feedback.language", "Language")}</dt>
        <dd className="text-text-primary">{i18n.language}</dd>
        {isProblem && context.errors.length > 0 && (
          <>
            <dt>{t("desktop.feedback.errors", "Latest errors")}</dt>
            <dd>
              <ul className="flex flex-col gap-1">
                {context.errors.map(({ code, at }, index) => (
                  <li
                    // biome-ignore lint/suspicious/noArrayIndexKey: the same error can come twice in a second.
                    key={index}
                    className="flex flex-wrap gap-x-3"
                  >
                    <code className="text-text-primary text-xs leading-5">
                      {code}
                    </code>
                    <time dateTime={at}>{time.format(new Date(at))}</time>
                  </li>
                ))}
              </ul>
            </dd>
          </>
        )}
      </dl>
    </SettingsSection>
  );
}
