import React from "react";
import { useTranslation } from "react-i18next";
import { Dropdown } from "../ui/Dropdown";
import { SettingContainer } from "../ui/SettingContainer";
import { useSettings } from "../../hooks/useSettings";
import { useOsType } from "../../hooks/useOsType";
import type { ReadingWindowMode as Mode } from "@/bindings";

interface ReadingWindowModeProps {
  descriptionMode?: "inline" | "tooltip";
  grouped?: boolean;
}

/**
 * When the reading window opens. Opening by itself for long texts is
 * disabled on Windows, which has no clean selection read.
 */
export const ReadingWindowMode: React.FC<ReadingWindowModeProps> = React.memo(
  ({ descriptionMode = "tooltip", grouped = false }) => {
    const { t } = useTranslation();
    const { getSetting, updateSetting, isUpdating } = useSettings();
    const autoLongUnavailable = useOsType() === "windows";

    const options = [
      {
        value: "manual",
        label: t("settings.reading.readingWindow.options.manual"),
      },
      {
        value: "keep_open",
        label: t("settings.reading.readingWindow.options.keepOpen"),
      },
      {
        value: "auto_long",
        label: t("settings.reading.readingWindow.options.autoLong"),
        disabled: autoLongUnavailable,
      },
    ];

    const stored = (getSetting("reading_window_mode") ?? "manual") as Mode;
    const selected =
      stored === "auto_long" && autoLongUnavailable ? "manual" : stored;

    const description = autoLongUnavailable
      ? `${t("settings.reading.readingWindow.description")} ${t("settings.reading.readingWindow.autoLongUnavailable")}`
      : t("settings.reading.readingWindow.description");

    return (
      <SettingContainer
        title={t("settings.reading.readingWindow.title")}
        description={description}
        descriptionMode={descriptionMode}
        grouped={grouped}
      >
        <Dropdown
          id="reading-window-mode"
          options={options}
          selectedValue={selected}
          onSelect={(value) =>
            updateSetting("reading_window_mode", value as Mode)
          }
          disabled={isUpdating("reading_window_mode")}
        />
      </SettingContainer>
    );
  },
);
