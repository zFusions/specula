import logoBlue from "../assets/brand/logo-blue.png";
import logoWhite from "../assets/brand/logo-white.png";

type Props = {
  variant?: "blue" | "white";
  size?: number;
  className?: string;
  alt?: string;
};

export function BrandLogo({
  variant = "blue",
  size = 40,
  className = "",
  alt = "Specula",
}: Props) {
  const src = variant === "white" ? logoWhite : logoBlue;
  return (
    <img
      src={src}
      alt={alt}
      width={size}
      height={size}
      className={`brand-logo ${className}`.trim()}
      decoding="async"
      draggable={false}
    />
  );
}