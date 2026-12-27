import * as DropdownMenuPrimitive from "@radix-ui/react-dropdown-menu";
import { Check, ChevronDown, Languages } from "lucide-react";
import { useId } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { menuContentCls, menuItemCls } from "@/client/components/menu-classes";
import type { Language } from "@/desktop/bindings.gen";
import { useBackend } from "@/desktop/lib/backend";

// Each language in its own name, so anyone finds theirs. In the order of the names.
const LANGUAGES: { value: Exclude<Language, "system">; label: string }[] = [
  { value: "en", label: "English" },
  { value: "pt-BR", label: "Português" },
];

// A button with the language in use, which opens the list of them, so it takes the same room with
// any number of languages.
export function LanguageMenu({ withSystem = false }: { withSystem?: boolean }) {
  const { t, i18n } = useTranslation();
  const { settings, change } = useBackend();
  const labelId = useId();
  const valueId = useId();
  const shown = LANGUAGES.find(({ value }) => value === i18n.language);
  const followsSystem = withSystem && settings.language === "system";
  const system = t("desktop.general.languageSystem", "Same as the computer");
  const options = [
    ...(withSystem ? [{ value: "system" as const, label: system }] : []),
    ...LANGUAGES,
  ];
  return (
    <DropdownMenuPrimitive.Root>
      <DropdownMenuPrimitive.Trigger asChild>
        <Button
          variant="secondary"
          className="font-normal"
          aria-labelledby={`${labelId} ${valueId}`}
        >
          <Languages aria-hidden="true" />
          <span id={labelId} hidden>
            {t("desktop.general.language", "Language of the app")}
          </span>
          <span id={valueId}>
            {followsSystem ? `${system} (${shown?.label})` : shown?.label}
          </span>
          <ChevronDown className="text-text-muted" aria-hidden="true" />
        </Button>
      </DropdownMenuPrimitive.Trigger>
      <DropdownMenuPrimitive.Portal>
        <DropdownMenuPrimitive.Content
          align="end"
          sideOffset={6}
          className={`${menuContentCls} max-h-(--radix-dropdown-menu-content-available-height) min-w-(--radix-dropdown-menu-trigger-width) overflow-y-auto`}
        >
          <DropdownMenuPrimitive.RadioGroup
            value={withSystem ? settings.language : shown?.value}
            onValueChange={(language) =>
              change((s) => ({ ...s, language: language as Language }))
            }
          >
            {options.map(({ value, label }) => (
              <DropdownMenuPrimitive.RadioItem
                key={value}
                value={value}
                lang={value === "system" ? undefined : value}
                className={menuItemCls}
              >
                <span className="flex-1">{label}</span>
                <span className="flex w-3.5 justify-center">
                  <DropdownMenuPrimitive.ItemIndicator>
                    <Check className="h-3.5 w-3.5" aria-hidden="true" />
                  </DropdownMenuPrimitive.ItemIndicator>
                </span>
              </DropdownMenuPrimitive.RadioItem>
            ))}
          </DropdownMenuPrimitive.RadioGroup>
        </DropdownMenuPrimitive.Content>
      </DropdownMenuPrimitive.Portal>
    </DropdownMenuPrimitive.Root>
  );
}
