/* Source: D:\LetsCode\UI_COMPONENTS (adapted crisp accessible toggle pattern, zero external deps) */
export function Switch({
  checked,
  disabled,
  label,
  onToggle,
}: {
  checked: boolean;
  disabled?: boolean;
  label: string;
  onToggle: () => void;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      className="switch"
      disabled={disabled}
      onClick={onToggle}
    >
      <span className="switch-knob" aria-hidden="true" />
    </button>
  );
}
