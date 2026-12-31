import { type ComponentProps, forwardRef } from "react";
import { Textarea } from "@/client/components/Textarea";
import { cn } from "@/client/lib/utils";

type Props = Omit<ComponentProps<typeof Textarea>, "value" | "ref"> & {
  value: string;
};

// A field as tall as its text, from `rows` up. The hidden copy of the text gives the height, because
// `field-sizing` is missing from the WebKit of older systems.
export const GrowingTextarea = forwardRef<HTMLTextAreaElement, Props>(
  ({ className, value, ...props }, ref) => (
    <div className="grid w-full *:col-start-1 *:row-start-1 *:min-w-0">
      <div
        aria-hidden="true"
        className={cn(
          "invisible border px-2.5 py-1.5 text-sm break-words whitespace-pre-wrap",
          className,
        )}
      >
        {/* A line that has just been opened has height only with something in it. */}
        {`${value}\u200b`}
      </div>
      <Textarea
        ref={ref}
        value={value}
        className={cn("block h-full resize-none overflow-y-hidden", className)}
        {...props}
      />
    </div>
  ),
);

GrowingTextarea.displayName = "GrowingTextarea";
