import { useId } from "react";
import { useTranslation } from "react-i18next";
import { cn } from "@/client/lib/utils";
import { SERVICES, type ServiceId } from "@/desktop/lib/services";
import { ServiceIcon } from "./ServiceIcon";

export type Service = ServiceId | "other";

export function ServicePicker({
  value,
  onChange,
  ...aria
}: {
  value: Service | null;
  onChange: (service: Service) => void;
  "aria-labelledby": string;
}) {
  const { t } = useTranslation();
  const name = useId();
  const services: { id: Service; name: string }[] = [
    ...SERVICES,
    { id: "other", name: t("desktop.assistant.other", "Other service") },
  ];
  return (
    <div
      role="radiogroup"
      className="grid grid-cols-2 gap-2 @md:grid-cols-4"
      {...aria}
    >
      {services.map(({ id, name: label }) => (
        <label
          key={id}
          className={cn(
            "border-border hover:border-border-hover text-text-secondary has-focus-visible:ring-accent-solid flex h-10 cursor-pointer items-center gap-2 rounded-md border px-3 text-sm font-medium transition-colors has-focus-visible:ring-2",
            {
              "border-accent-solid hover:border-accent-solid bg-bg-hover text-text-primary":
                id === value,
            },
          )}
        >
          <input
            type="radio"
            className="sr-only"
            name={name}
            value={id}
            checked={id === value}
            onChange={() => onChange(id)}
          />
          <ServiceIcon id={id} />
          <span className="truncate">{label}</span>
        </label>
      ))}
    </div>
  );
}
