import { useId } from "react";
import { useTranslation } from "react-i18next";
import { Select } from "@/client/components/Select";
import { SettingsRow } from "@/client/components/SettingsSection";
import type { Device } from "@/desktop/bindings.gen";

// Which microphone or speaker to use. A chosen one that is unplugged stays chosen, and is used again
// when it comes back.
export function DeviceSelect({
  label,
  devices,
  value,
  onChange,
}: {
  label: string;
  devices: Device[];
  value: string | null;
  onChange: (id: string | null) => void;
}) {
  const { t } = useTranslation();
  const id = useId();
  const isMissing =
    value !== null && !devices.some((device) => device.id === value);
  return (
    <SettingsRow label={<label htmlFor={id}>{label}</label>}>
      <div className="@lg:w-64">
        <Select
          id={id}
          value={value ?? ""}
          onChange={(event) => onChange(event.target.value || null)}
        >
          <option value="">
            {t("desktop.devices.system", "System default")}
          </option>
          {isMissing && (
            <option value={value}>
              {t("desktop.devices.missing", "Selected but disconnected")}
            </option>
          )}
          {devices.map((device) => (
            <option key={device.id} value={device.id}>
              {device.name}
            </option>
          ))}
        </Select>
      </div>
    </SettingsRow>
  );
}
