import type { ButtonHTMLAttributes } from "react";

type Props = ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: "primary" | "ghost" | "danger" | "default";
  size?: "sm" | "md";
  block?: boolean;
};

export function Button({
  variant = "default",
  size = "md",
  block = false,
  className = "",
  type = "button",
  children,
  ...props
}: Props) {
  const parts = ["btn"];
  if (variant === "primary") parts.push("btn-primary");
  else if (variant === "ghost") parts.push("btn-ghost");
  else if (variant === "danger") parts.push("btn-danger");
  if (size === "sm") parts.push("btn-sm");
  if (block) parts.push("btn-block");
  return (
    <button
      type={type}
      className={`${parts.join(" ")} ${className}`.trim()}
      {...props}
    >
      {children}
    </button>
  );
}
