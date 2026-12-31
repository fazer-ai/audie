import { Bell, X } from "lucide-react";
import { type FormEvent, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { Input } from "@/client/components/Input";
import { Modal, useModalController } from "@/client/components/Modal";
import { useToast } from "@/client/components/Toast";
import { cn } from "@/client/lib/utils";
import { commands, type FeedbackOutcome } from "@/desktop/bindings.gen";
import { EMAIL } from "@/desktop/lib/email";
import { toAppError } from "@/desktop/lib/errors";
import { useAction } from "@/desktop/lib/useAction";
import { ON_BANNER, ProBanner } from "./ProBanner";

// Tells about audie Pro and puts the person on its list without leaving the app.
export function Waitlist({ onJoined }: { onJoined?: () => void }) {
  const { t } = useTranslation();
  const about = useModalController();
  const title = t("desktop.pro.title", "audie Pro coming soon");
  return (
    <>
      <Button
        variant={onJoined ? "primary" : "secondary"}
        size={onJoined ? "sm" : undefined}
        onClick={() => about.open()}
      >
        {onJoined && <Bell aria-hidden="true" />}
        {t("desktop.pro.join", "Notify me")}
      </Button>
      <Modal modal={about} size="sm" ariaLabel={title}>
        <ProBanner isMoving className="h-32 rounded-t-xl" />
        <div className="flex flex-col gap-4 p-6">
          <div className="flex flex-col gap-1 text-center">
            <h2 className="text-text-primary text-xl font-semibold">{title}</h2>
            <p className="text-text-secondary text-sm text-balance">
              {t(
                "desktop.pro.modalText",
                "Enter your email to get notified when Pro launches.",
              )}
            </p>
          </div>
          <SignUp
            onJoined={() => {
              about.close();
              onJoined?.();
            }}
          />
        </div>
        {/* After the form, so that the window opens with the cursor in the field. */}
        <Button
          variant="ghost"
          size="sm"
          className={cn("absolute top-3 right-3 w-8 px-0", ON_BANNER)}
          aria-label={t("desktop.pro.close", "Close")}
          onClick={() => about.close()}
        >
          <X aria-hidden="true" />
        </Button>
      </Modal>
    </>
  );
}

function SignUp({ onJoined }: { onJoined: () => void }) {
  const { t, i18n } = useTranslation();
  const { showToast } = useToast();
  const { run, isRunning } = useAction();
  const [email, setEmail] = useState("");
  const [isWrong, setIsWrong] = useState(false);

  const says: Record<FeedbackOutcome, string> = {
    sent: t("desktop.pro.joined", "Done. We'll email you when Pro is out."),
    offline: t(
      "desktop.pro.offline",
      "No connection now. audie saved your email and will try again.",
    ),
    tooMany: t(
      "desktop.pro.tooMany",
      "Too many attempts. audie saved your email and will try again.",
    ),
    notTaken: t(
      "desktop.pro.notTaken",
      "Couldn't sign you up now. audie saved your email and will try again.",
    ),
  };

  const join = async (event: FormEvent) => {
    event.preventDefault();
    if (isRunning) return;
    const address = email.trim();
    if (!EMAIL.test(address)) {
      setIsWrong(true);
      return;
    }
    await run(async () => {
      let outcome: FeedbackOutcome;
      try {
        outcome = await commands.waitlistJoin(address, i18n.language);
      } catch (thrown) {
        if (toAppError(thrown).code !== "email_refused") throw thrown;
        setIsWrong(true);
        return;
      }
      setEmail("");
      showToast(says[outcome], outcome === "sent" ? "success" : "info");
      onJoined();
    });
  };

  return (
    <form
      noValidate
      onSubmit={(event) => void join(event)}
      className="flex flex-col gap-2"
    >
      <div className="flex items-start gap-2">
        <div className="min-w-0 flex-1">
          <Input
            type="email"
            autoComplete="email"
            maxLength={254}
            aria-label={t("desktop.pro.email", "Your email")}
            placeholder={t("desktop.pro.email", "Your email")}
            aria-invalid={isWrong}
            value={email}
            onChange={(event) => {
              setIsWrong(false);
              setEmail(event.target.value);
            }}
          />
          {isWrong && (
            <p role="alert" className="text-error mt-1 text-xs">
              {t(
                "desktop.feedback.emailWrong",
                "Invalid email. Check the address.",
              )}
            </p>
          )}
        </div>
        <Button type="submit" disabled={isRunning}>
          {t("desktop.pro.join", "Notify me")}
        </Button>
      </div>
      <p className="text-text-muted text-center text-xs">
        {t(
          "desktop.pro.privacy",
          "Your email will only be used for this notification.",
        )}
      </p>
    </form>
  );
}
