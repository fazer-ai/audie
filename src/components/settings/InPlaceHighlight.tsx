import React from "react";
import { useTranslation } from "react-i18next";
import { ToggleSwitch } from "../ui/ToggleSwitch";
import { useSettings } from "../../hooks/useSettings";
import { useOsType } from "../../hooks/useOsType";

interface InPlaceHighlightProps {
  descriptionMode?: "inline" | "tooltip";
  grouped?: boolean;
}

/**
 * Draws the highlight over the text in the app it was selected from. Only
 * on macOS: on Windows and Linux the overlay always shows the text.
 */
export const InPlaceHighlight: React.FC<InPlaceHighlightProps> = React.memo(
  ({ descriptionMode = "tooltip", grouped = false }) => {
    const { t } = useTranslation();
    const { getSetting, updateSetting, isUpdating } = useSettings();
    const isMac = useOsType() === "macos";

    if (!isMac) return null;

    const enabled = getSetting("in_place_highlight") ?? true;

    return (
      <ToggleSwitch
        checked={enabled}
        onChange={(value) => updateSetting("in_place_highlight", value)}
        isUpdating={isUpdating("in_place_highlight")}
        label={t("settings.reading.inPlace.title")}
        description={t("settings.reading.inPlace.description")}
        descriptionMode={descriptionMode}
        grouped={grouped}
        tooltipPosition="bottom"
      />
    );
  },
);
