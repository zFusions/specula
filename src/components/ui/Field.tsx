import type { InputHTMLAttributes } from "react";
import { CustomSelect, type SelectOption } from "./CustomSelect";

export function Field(props: InputHTMLAttributes<HTMLInputElement>) {
  const type = props.type ?? "text";
  return (
    <input
      {...props}
      className={`field field--${type} ${props.className ?? ""}`.trim()}
    />
  );
}

type SelectFieldProps = {
  value: string;
  onChange: (value: string) => void;
  options: SelectOption[];
  disabled?: boolean;
  className?: string;
  ariaLabel?: string;
  placeholder?: string;
};

export function SelectField({
  value,
  onChange,
  options,
  disabled,
  className,
  ariaLabel,
  placeholder,
}: SelectFieldProps) {
  return (
    <CustomSelect
      value={value}
      options={options}
      onChange={onChange}
      disabled={disabled}
      className={className}
      ariaLabel={ariaLabel}
      placeholder={placeholder}
    />
  );
}