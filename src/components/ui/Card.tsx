import { type ReactNode } from "react";

type Props = {
  children: ReactNode;
  className?: string;
  padded?: boolean;
};

export function Card({ children, className = "", padded = true }: Props) {
  return (
    <div className={`panel ${padded ? "panel-pad" : ""} ${className}`}>
      {children}
    </div>
  );
}
