// 选中状态由调用方传入，点击只回调，等订阅更新后再显示。
import "./Switch.css";

export function Switch(props: { checked: boolean; label: string; disabled?: boolean; onChange: (on: boolean) => void }) {
  return (
    <button
      type="button"
      role="switch"
      class="iw-switch"
      aria-checked={props.checked}
      aria-label={props.label}
      disabled={props.disabled}
      onClick={() => props.onChange(!props.checked)}
    >
      <span class="iw-switch__knob" />
    </button>
  );
}
