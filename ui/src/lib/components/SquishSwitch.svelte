<script lang="ts">
  let {
    checked = false,
    disabled = false,
    ariaLabel = "",
    size = "md",
    onchange,
  }: {
    checked: boolean;
    disabled?: boolean;
    ariaLabel?: string;
    size?: "sm" | "md";
    onchange: (checked: boolean) => void;
  } = $props();

  function triggerToggle() {
    if (disabled) return;
    onchange(!checked);
  }

  function handleKeyDown(e: KeyboardEvent) {
    if (disabled) return;
    if (e.key === " " || e.key === "Enter") {
      e.preventDefault();
      triggerToggle();
    }
  }
</script>

<button
  type="button"
  role="switch"
  aria-checked={checked}
  aria-label={ariaLabel || undefined}
  {disabled}
  onclick={triggerToggle}
  onkeydown={handleKeyDown}
  class="sw-track {size === 'sm' ? 'sw-sm' : 'sw-md'}"
  class:sw-checked={checked}
>
  <span class="sw-thumb" aria-hidden="true"></span>
</button>

<style>
  .sw-track {
    position: relative;
    display: inline-flex;
    flex-shrink: 0;
    align-items: center;
    border-radius: 9999px;
    border: 1px solid var(--border-strong);
    background-color: var(--icon-tile);
    padding: 2px;
    cursor: pointer;
    user-select: none;
    transition:
      background-color 180ms var(--ease-out),
      border-color 180ms var(--ease-out),
      transform 140ms var(--ease-tactile);
  }

  .sw-track:active:not(:disabled) {
    transform: scale(0.95);
    box-shadow: inset 0 1px 2px var(--glass-inner-top);
  }

  .sw-md {
    --track-w: 44px;
    --track-h: 26px;
    --thumb-size: 20px;
    --thumb-travel: 18px;
    width: var(--track-w);
    height: var(--track-h);
  }

  .sw-sm {
    --track-w: 38px;
    --track-h: 22px;
    --thumb-size: 16px;
    --thumb-travel: 16px;
    width: var(--track-w);
    height: var(--track-h);
  }

  .sw-track.sw-checked {
    background-color: var(--primary-fill);
    border-color: var(--primary-fill);
  }

  .sw-track:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .sw-thumb {
    display: block;
    width: var(--thumb-size);
    height: var(--thumb-size);
    border-radius: 9999px;
    background-color: var(--surface);
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.22);
    transform: translate3d(0, 0, 0);
    transition:
      transform 260ms var(--ease-tactile),
      background-color 180ms var(--ease-out);
  }

  .sw-track.sw-checked .sw-thumb {
    background-color: var(--primary-fg);
    transform: translate3d(var(--thumb-travel), 0, 0);
  }

  .sw-track:active:not(:disabled):not(.sw-checked) .sw-thumb {
    transform: translate3d(0, 0, 0) scale(1.14, 0.92);
  }

  .sw-track:active:not(:disabled).sw-checked .sw-thumb {
    transform: translate3d(var(--thumb-travel), 0, 0) scale(1.14, 0.92);
  }
</style>
