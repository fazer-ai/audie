import {
  AudioLines,
  HistoryIcon,
  Info,
  type LucideIcon,
  MessageSquarePlus,
  Mic,
  Settings2,
  SlidersHorizontal,
} from "lucide-react";
import {
  type ComponentType,
  type ReactNode,
  useEffect,
  useRef,
  useState,
} from "react";
import { useTranslation } from "react-i18next";
import { useTheme } from "@/client/contexts/ThemeContext";
import { cn } from "@/client/lib/utils";
import { commands } from "@/desktop/bindings.gen";
import { Brand } from "./components/Brand";
import { FileDrop } from "./components/FileDrop";
import { NoticeBar } from "./components/NoticeBar";
import { PageHeader } from "./components/PageHeader";
import { ProCard, useProCard } from "./components/ProCard";
import { ScrollArea } from "./components/ScrollArea";
import { useBackend } from "./lib/backend";
import { setFeedbackKind } from "./lib/feedbackDraft";
import { useLive } from "./lib/live";
import {
  NavigationContext,
  type SectionKey,
  useNavigationKeys,
  useVisits,
} from "./lib/navigation";
import { ReportContext } from "./lib/report";
import { useScrollMemory } from "./lib/useScrollMemory";
import { Onboarding } from "./onboarding/Onboarding";
import { AboutScreen } from "./screens/AboutScreen";
import { AdvancedScreen } from "./screens/AdvancedScreen";
import { DictationScreen } from "./screens/DictationScreen";
import { FeedbackScreen } from "./screens/FeedbackScreen";
import { GeneralScreen } from "./screens/GeneralScreen";
import { HistoryScreen } from "./screens/HistoryScreen";
import { IntelOnApple } from "./screens/IntelOnApple";
import { ReadingScreen } from "./screens/ReadingScreen";

export function App() {
  usePreferences();
  const { info, settings } = useBackend();
  const [goesOn, setGoesOn] = useState(false);
  const hasProCard = useProCard();
  if (info.intelOnApple && !goesOn) {
    return <IntelOnApple onKeep={() => setGoesOn(true)} />;
  }
  const { step } = settings.onboarding;
  if (step !== "finished") return <Onboarding step={step} />;
  return <Settings hasProCard={hasProCard} />;
}

function Settings({ hasProCard }: { hasProCard: boolean }) {
  const { t } = useTranslation();
  const { current, canGoBack, canGoForward, move, goTo } = useVisits("reading");
  const { info, status } = useBackend();
  const isMac = info.platform === "macos";
  // Said beside the download, in the reading screen.
  const isForModel = status.notice?.code === "picture_model_missing";
  const before = useRef(current.section);
  const scroller = useRef<HTMLDivElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  useNavigationKeys(isMac, move);
  useScrollMemory(current.id, scroller);
  const update = useLive("update", commands.updateState);
  useEffect(() => {
    if (isForModel) goTo("reading");
  }, [isForModel, goTo]);
  useEffect(() => {
    const hasLeft =
      before.current === "reading" && current.section !== "reading";
    before.current = current.section;
    // It was seen, and the next one has to bring the person back.
    if (isForModel && hasLeft) void commands.dismissNotice();
  }, [isForModel, current.section]);
  const sections: {
    key: SectionKey;
    label: string;
    icon: LucideIcon;
    screen: ComponentType;
  }[] = [
    {
      key: "reading",
      label: t("desktop.nav.reading", "Reading"),
      icon: AudioLines,
      screen: ReadingScreen,
    },
    {
      key: "dictation",
      label: t("desktop.nav.dictation", "Dictation"),
      icon: Mic,
      screen: DictationScreen,
    },
    {
      key: "history",
      label: t("desktop.nav.history", "History"),
      icon: HistoryIcon,
      screen: HistoryScreen,
    },
    {
      key: "general",
      label: t("desktop.nav.general", "General"),
      icon: Settings2,
      screen: GeneralScreen,
    },
    {
      key: "advanced",
      label: t("desktop.nav.advanced", "Advanced"),
      icon: SlidersHorizontal,
      screen: AdvancedScreen,
    },
    {
      key: "about",
      label: t("desktop.nav.about", "About"),
      icon: Info,
      screen: AboutScreen,
    },
  ];
  const feedback = {
    key: "feedback" as const,
    label: t("desktop.nav.feedback", "Feedback"),
    icon: MessageSquarePlus,
    screen: FeedbackScreen,
  };
  const section = [...sections, feedback].find(
    ({ key }) => key === current.section,
  );
  if (!section) return null;
  const Screen = section.screen;
  const report =
    current.section === "feedback"
      ? null
      : () => {
          setFeedbackKind("problem");
          goTo("feedback");
        };
  return (
    <NavigationContext.Provider value={goTo}>
      <ReportContext.Provider value={report}>
        <div className="flex h-dvh">
          <div className="flex w-56 shrink-0 flex-col gap-4 p-3 select-none">
            <Brand className="px-2 pt-1" />
            <ScrollArea scroller={menu} fade="from-bg-primary">
              <nav
                aria-label={t("desktop.nav.label", "Sections")}
                className="flex flex-col gap-0.5"
              >
                {sections.map(({ key, label, icon }) => (
                  <SidebarButton
                    key={key}
                    label={label}
                    icon={icon}
                    isCurrent={key === current.section}
                    onClick={() => goTo(key)}
                  >
                    {key === "about" && update?.kind === "available" && (
                      <span className="bg-accent-solid ml-auto size-2 rounded-full">
                        <span className="sr-only">
                          {t("desktop.nav.update", "New version")}
                        </span>
                      </span>
                    )}
                  </SidebarButton>
                ))}
              </nav>
            </ScrollArea>
            <div className="flex shrink-0 flex-col">
              {hasProCard && <ProCard />}
              <SidebarButton
                label={feedback.label}
                icon={feedback.icon}
                isCurrent={current.section === "feedback"}
                onClick={() => goTo("feedback")}
              />
            </div>
          </div>
          <main className="border-border bg-bg-secondary my-2 mr-2 flex min-w-0 flex-1 flex-col overflow-hidden rounded-lg border">
            <PageHeader
              title={section.label}
              isMac={isMac}
              canGoBack={canGoBack}
              canGoForward={canGoForward}
              onMove={move}
            />
            <ScrollArea scroller={scroller}>
              <div
                key={current.id}
                className="mx-auto flex max-w-2xl flex-col gap-8 px-6 py-6"
              >
                {!isForModel && <NoticeBar />}
                <Screen />
              </div>
            </ScrollArea>
          </main>
        </div>
        <FileDrop />
      </ReportContext.Provider>
    </NavigationContext.Provider>
  );
}

function SidebarButton({
  label,
  icon: Icon,
  isCurrent,
  onClick,
  children,
}: {
  label: string;
  icon: LucideIcon;
  isCurrent: boolean;
  onClick: () => void;
  children?: ReactNode;
}) {
  return (
    <button
      type="button"
      aria-current={isCurrent ? "page" : undefined}
      onClick={onClick}
      className={cn(
        "text-text-secondary hover:bg-bg-hover flex h-8 w-full shrink-0 items-center gap-2 rounded-md px-2 text-left text-sm font-medium transition-colors",
        { "bg-bg-hover text-text-primary": isCurrent },
      )}
    >
      <Icon className="size-4 shrink-0" aria-hidden="true" />
      {label}
      {children}
    </button>
  );
}

// Rust keeps the theme and the language. The template's providers draw them.
function usePreferences() {
  const { i18n } = useTranslation();
  const { setTheme } = useTheme();
  const { theme, language } = useBackend().settings;
  useEffect(
    () => setTheme(theme === "system" ? "auto" : theme),
    [theme, setTheme],
  );
  useEffect(() => {
    const system = navigator.language.toLowerCase().startsWith("pt")
      ? "pt-BR"
      : "en";
    void i18n.changeLanguage(language === "system" ? system : language);
  }, [language, i18n]);
}
