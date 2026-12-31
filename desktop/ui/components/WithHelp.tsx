import type { ReactNode } from "react";
import { HelpPopover } from "@/client/components/HelpPopover";

// A label with a `?` beside it, for what helps to decide and is not needed to act.
export function WithHelp({
  children,
  label,
  help,
}: {
  children?: ReactNode;
  label: string;
  help: string;
}) {
  return (
    <span className="flex items-center gap-1.5">
      {children ?? label}
      <HelpPopover label={label} content={help} />
    </span>
  );
}
