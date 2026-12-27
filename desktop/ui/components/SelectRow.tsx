import { type ReactNode, useId } from "react";
import { Select } from "@/client/components/Select";
import { SettingsRow } from "@/client/components/SettingsSection";

export function SelectRow<T extends string>({
  label,
  description,
  value,
  options,
  onChange,
  action,
}: {
  label: string;
  description?: ReactNode;
  value: T;
  options: { value: T; label: string }[];
  onChange: (value: T) => void;
  // A button beside it.
  action?: ReactNode;
}) {
  const id = useId();
  return (
    <SettingsRow
      label={<label htmlFor={id}>{label}</label>}
      description={description}
    >
      <div className="flex items-center gap-2">
        {action}
        <div className="min-w-0 flex-1 @lg:w-56 @lg:flex-none">
          <Select
            id={id}
            value={value}
            onChange={(event) => onChange(event.target.value as T)}
          >
            {options.map((option) => (
              <option key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </Select>
        </div>
      </div>
    </SettingsRow>
  );
}
