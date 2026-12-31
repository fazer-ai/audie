import { type ReactNode, useId } from "react";
import { Select } from "@/client/components/Select";
import { SettingsRow } from "@/client/components/SettingsSection";
import { WithHelp } from "./WithHelp";

export function SelectRow<T extends string>({
  label,
  description,
  help,
  value,
  options,
  onChange,
  action,
}: {
  label: string;
  description?: ReactNode;
  // Behind a `?` beside the label.
  help?: string;
  value: T;
  options: { value: T; label: string }[];
  onChange: (value: T) => void;
  // A button beside it.
  action?: ReactNode;
}) {
  const id = useId();
  const name = <label htmlFor={id}>{label}</label>;
  return (
    <SettingsRow
      label={
        help ? (
          <WithHelp label={label} help={help}>
            {name}
          </WithHelp>
        ) : (
          name
        )
      }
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
