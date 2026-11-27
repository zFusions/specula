import { useRef } from "react";

type Props = {
  checked: boolean;
  onChange: (v: boolean) => void;
  label?: string;
  hint?: string;
  disabled?: boolean;
  /** control = interrupteur seul (tableau) · inline = pastille · row = ligne réglage */
  layout?: "row" | "inline" | "control";
};

export function Toggle({
  checked,
  onChange,
  label,
  hint,
  disabled,
  layout = "row",
}: Props) {
  const lock = useRef(false);

  const flip = () => {
    if (disabled || lock.current) return;
    lock.current = true;
    onChange(!checked);
    window.setTimeout(() => {
      lock.current = false;
    }, 280);
  };

  const control = (
    <button
      type="button"
      onClick={flip}
      disabled={disabled}
      aria-checked={checked}
      aria-label={label}
      role="switch"
      className="switch"
    />
  );

  if (layout === "control" || (!label && layout !== "inline")) {
    return control;
  }

  if (layout === "inline") {
    return (
      <span className="switch-row">
        {control}
        <span className="switch-copy">{label}</span>
      </span>
    );
  }

  return (
    <div className="setting-row">
      <div className="setting-row__copy">
        <span className="setting-row__label">{label}</span>
        {hint ? <span className="setting-row__hint">{hint}</span> : null}
      </div>
      {control}
    </div>
  );
}