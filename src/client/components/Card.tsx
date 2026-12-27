import type { HTMLAttributes, ReactNode, Ref } from "react";
import { cn } from "@/client/lib/utils";

interface CardProps extends HTMLAttributes<HTMLDivElement> {
  children: ReactNode;
  ref?: Ref<HTMLDivElement>;
}

export function Card({ children, className, ...props }: CardProps) {
  return (
    <div
      className={cn(
        "border-border bg-bg-secondary rounded-lg border p-5",
        className,
      )}
      {...props}
    >
      {children}
    </div>
  );
}
