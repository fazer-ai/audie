import React from "react";
import { useTranslation } from "react-i18next";
import { ToggleSwitch } from "../ui/ToggleSwitch";
import { useSettings } from "../../hooks/useSettings";

interface WordHighlightProps {
  descriptionMode?: "inline" | "tooltip";
  grouped?: boolean;
}

/** Highlights the word being read, besides the sentence. */
export const WordHighlight: React.FC<WordHighlightProps> = React.memo(
  ({ descriptionMode = "tooltip", grouped = false }) => {
    const { t } = useTranslation();
    const { getSetting, updateSetting, isUpdating } = useSettings();

    const enabled = getSetting("word_highlight") ?? true;

    return (
      <ToggleSwitch
        checked={enabled}
        onChange={(value) => updateSetting("word_highlight", value)}
        isUpdating={isUpdating("word_highlight")}
        label={t("settings.reading.wordHighlight.title")}
        description={t("settings.reading.wordHighlight.description")}
        descriptionMode={descriptionMode}
        grouped={grouped}
        tooltipPosition="bottom"
      />
    );
  },
);
