import { type ComponentProps, forwardRef } from "react";
import { Textarea } from "@/client/components/Textarea";

// The instructions for the AI are long and rarely read: a low field that scrolls, and that the person
// can pull a little taller.
export const InstructionsField = forwardRef<
  HTMLTextAreaElement,
  Omit<ComponentProps<typeof Textarea>, "ref" | "className" | "rows">
>((props, ref) => (
  <Textarea
    ref={ref}
    className="block h-28 max-h-56 min-h-20 font-mono text-xs"
    {...props}
  />
));

InstructionsField.displayName = "InstructionsField";
