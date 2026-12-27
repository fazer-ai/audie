import { CircleCheck } from "lucide-react";
import type { ReactNode } from "react";

// What to do, in order, and the word that it worked. Both take one line, so nothing moves in between.
export function Instructions({
  steps,
  success,
  isDone,
}: {
  steps: { key: string; content: ReactNode }[];
  success: string;
  isDone: boolean;
}) {
  return (
    <div role="status" className="flex min-h-7 items-center">
      {isDone ? (
        <p className="text-success flex items-center gap-2 text-sm font-medium">
          <CircleCheck className="size-5" aria-hidden="true" />
          {success}
        </p>
      ) : (
        <ol className="flex flex-wrap items-center gap-x-6 gap-y-2">
          {steps.map(({ key, content }, index) => (
            <li
              key={key}
              className="text-text-primary flex items-center gap-2.5 text-sm"
            >
              <span
                aria-hidden="true"
                className="bg-bg-tertiary text-text-secondary flex size-5 shrink-0 items-center justify-center rounded-full text-xs font-medium"
              >
                {index + 1}
              </span>
              <span className="flex flex-wrap items-center gap-1.5">
                {content}
              </span>
            </li>
          ))}
        </ol>
      )}
    </div>
  );
}

export const TEXT_BOX =
  "border-border bg-bg-primary text-text-primary w-full rounded-lg border p-4 text-base leading-relaxed";
