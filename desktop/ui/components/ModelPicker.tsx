import * as PopoverPrimitive from "@radix-ui/react-popover";
import { Check, ChevronDown, Search } from "lucide-react";
import { type KeyboardEvent, useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { menuContentCls } from "@/client/components/menu-classes";
import { cn } from "@/client/lib/utils";

interface Option {
  value: string;
  label: string;
}

// An AI model out of a list that can have hundreds: the field opens a search, and what is typed there
// can be chosen too, since a service does not always list every model it has.
export function ModelPicker({
  value,
  none,
  canChooseNone = false,
  suggested,
  others,
  disabled = false,
  waiting,
  onChange,
  ...aria
}: {
  value: string;
  // What an empty value is called.
  none: string;
  canChooseNone?: boolean;
  suggested: readonly string[];
  others: readonly string[];
  disabled?: boolean;
  // Shown in the field instead of the value, while there is nothing to choose from.
  waiting?: React.ReactNode;
  onChange: (model: string) => void;
  "aria-labelledby": string;
}) {
  const { t } = useTranslation();
  const valueId = useId();
  const listId = useId();
  const [isOpen, setIsOpen] = useState(false);
  const [search, setSearch] = useState("");
  const [at, setAt] = useState(0);
  const list = useRef<HTMLDivElement>(null);

  const typed = search.trim();
  const isWanted = (name: string) =>
    name.toLowerCase().includes(typed.toLowerCase());
  const named = (names: readonly string[]): Option[] =>
    names.filter(isWanted).map((name) => ({ value: name, label: name }));
  const isListed = [...suggested, ...others].includes(typed);
  // One that is in use and that the service does not list.
  const own =
    value && ![...suggested, ...others].includes(value) ? [value] : [];
  // Not on the list, so it can only be chosen as it was typed.
  const isUnknown = typed !== "" && !isListed && !own.includes(typed);
  const groups: { label?: string; options: Option[] }[] = [
    {
      options: [
        ...(canChooseNone && !typed ? [{ value: "", label: none }] : []),
        ...named(own),
      ],
    },
    {
      label: t("desktop.assistant.suggested", "Suggested models"),
      options: named(suggested),
    },
    {
      label: t("desktop.assistant.allModels", "Other models"),
      options: named(others),
    },
    {
      options: isUnknown
        ? [
            {
              value: typed,
              label: t("desktop.assistant.useTyped", "Use “{{name}}”", {
                name: typed,
              }),
            },
          ]
        : [],
    },
  ].filter(({ options }) => options.length > 0);
  const options = groups.flatMap((group) => group.options);
  const current = Math.min(at, options.length - 1);
  const optionId = (index: number) => `${listId}-${index}`;

  // biome-ignore lint/correctness/useExhaustiveDependencies: the option to show is the one of now
  useEffect(() => {
    if (isOpen)
      list.current
        ?.querySelector("[data-current=true]")
        ?.scrollIntoView({ block: "nearest" });
  }, [current, isOpen]);

  const toggle = (open: boolean) => {
    setIsOpen(open);
    setSearch("");
    const all = [
      ...(canChooseNone ? [""] : []),
      ...own,
      ...suggested,
      ...others,
    ];
    setAt(Math.max(0, all.indexOf(value)));
  };
  const choose = (model: string) => {
    onChange(model);
    setIsOpen(false);
  };
  const onKeyDown = (event: KeyboardEvent) => {
    const last = options.length - 1;
    const next = {
      ArrowDown: current >= last ? 0 : current + 1,
      ArrowUp: current <= 0 ? last : current - 1,
      PageDown: Math.min(last, current + 8),
      PageUp: Math.max(0, current - 8),
    }[event.key];
    if (next !== undefined) {
      event.preventDefault();
      setAt(next);
    } else if (event.key === "Enter" && !event.nativeEvent.isComposing) {
      event.preventDefault();
      const option = options[current];
      if (option) choose(option.value);
    } else if (event.key === "Tab") {
      // As a native list does: it closes, and the focus goes back to the field.
      event.preventDefault();
      setIsOpen(false);
    }
  };

  let index = -1;
  return (
    <PopoverPrimitive.Root open={isOpen} onOpenChange={toggle}>
      <PopoverPrimitive.Trigger asChild>
        <button
          type="button"
          disabled={disabled}
          aria-haspopup="listbox"
          aria-labelledby={`${aria["aria-labelledby"]} ${valueId}`}
          onKeyDown={(event) => {
            if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
            event.preventDefault();
            toggle(true);
          }}
          className="border-border-hover bg-bg-tertiary text-text-primary focus-visible:border-border-focus focus-visible:ring-accent-soft flex h-8 w-full items-center gap-2 rounded-md border px-2.5 text-left text-sm transition-colors focus:outline-none focus-visible:ring-2 disabled:opacity-60"
        >
          <span
            id={valueId}
            className={cn("flex min-w-0 flex-1 items-center gap-2", {
              "text-text-muted": waiting !== undefined || !value,
            })}
          >
            {waiting ?? <span className="truncate">{value || none}</span>}
          </span>
          <ChevronDown
            aria-hidden="true"
            className="text-text-muted size-4 shrink-0"
          />
        </button>
      </PopoverPrimitive.Trigger>
      <PopoverPrimitive.Portal>
        <PopoverPrimitive.Content
          align="start"
          sideOffset={4}
          collisionPadding={8}
          aria-labelledby={aria["aria-labelledby"]}
          className={cn(
            menuContentCls,
            "flex max-h-[min(20rem,var(--radix-popover-content-available-height))] w-(--radix-popover-trigger-width) flex-col p-0",
          )}
        >
          <div className="border-border flex h-9 shrink-0 items-center gap-2 border-b px-2.5">
            <Search
              aria-hidden="true"
              className="text-text-muted size-4 shrink-0"
            />
            <input
              role="combobox"
              aria-expanded="true"
              aria-autocomplete="list"
              aria-controls={listId}
              aria-activedescendant={
                options.length > 0 ? optionId(current) : undefined
              }
              aria-label={t("desktop.assistant.searchModel", "Search by name")}
              placeholder={t("desktop.assistant.searchModel", "Search by name")}
              autoComplete="off"
              spellCheck={false}
              value={search}
              onChange={(event) => {
                setSearch(event.target.value);
                setAt(0);
              }}
              onKeyDown={onKeyDown}
              className="text-text-primary placeholder:text-text-muted min-w-0 flex-1 bg-transparent text-sm outline-none"
            />
          </div>
          <div
            ref={list}
            id={listId}
            role="listbox"
            aria-labelledby={aria["aria-labelledby"]}
            className="min-h-0 overflow-y-auto p-1"
          >
            {isUnknown && options.length === 1 && (
              <p className="text-text-muted px-2 py-1.5 text-sm">
                {t("desktop.assistant.noModels", "No model with that name")}
              </p>
            )}
            {groups.map((group) => (
              // biome-ignore lint/a11y/useSemanticElements: a fieldset cannot be inside a listbox
              <div
                key={group.options[0]?.value}
                role="group"
                aria-label={group.label}
              >
                {group.label && (
                  <div
                    aria-hidden="true"
                    className="text-text-muted px-2 pt-2 pb-1 text-xs font-medium"
                  >
                    {group.label}
                  </div>
                )}
                {group.options.map((option) => {
                  index += 1;
                  const here = index;
                  return (
                    // biome-ignore lint/a11y/useKeyWithClickEvents: the keys are the ones of the search
                    // biome-ignore lint/a11y/useFocusableInteractive: the focus stays in the search
                    <div
                      key={option.value}
                      id={optionId(here)}
                      role="option"
                      aria-selected={option.value === value}
                      data-current={here === current}
                      onPointerMove={() => setAt(here)}
                      onClick={() => choose(option.value)}
                      className={cn(
                        "text-text-secondary flex cursor-default items-center gap-2 rounded-md px-2 py-1.5 text-sm",
                        { "bg-bg-hover text-text-primary": here === current },
                      )}
                    >
                      <span className="min-w-0 flex-1 wrap-anywhere">
                        {option.label}
                      </span>
                      {option.value === value && (
                        <Check
                          aria-hidden="true"
                          className="text-accent size-4 shrink-0"
                        />
                      )}
                    </div>
                  );
                })}
              </div>
            ))}
          </div>
        </PopoverPrimitive.Content>
      </PopoverPrimitive.Portal>
    </PopoverPrimitive.Root>
  );
}
