<script lang="ts">
  import { onMount } from "svelte";
  import { cubicOut } from "svelte/easing";
  import { fly } from "svelte/transition";

  import Icon from "$lib/components/ui/Icon.svelte";

  type ToastMode = "offline" | "online" | null;

  let mode = $state<ToastMode>(null);
  let dismissed = $state(false);
  let reduced = $state(false);
  let hideTimer: ReturnType<typeof setTimeout> | null = null;

  function clearHideTimer(): void {
    if (hideTimer) {
      clearTimeout(hideTimer);
      hideTimer = null;
    }
  }

  onMount(() => {
    const mq = window.matchMedia("(prefers-reduced-motion: reduce)");
    reduced = mq.matches;
    const onMotion = (e: MediaQueryListEvent) => (reduced = e.matches);
    mq.addEventListener("change", onMotion);

    let wasOffline = !navigator.onLine;
    if (wasOffline) {
      mode = "offline";
      dismissed = false;
    }

    const handleOffline = () => {
      clearHideTimer();
      wasOffline = true;
      dismissed = false;
      mode = "offline";
    };

    const handleOnline = () => {
      clearHideTimer();
      if (!wasOffline) return;
      wasOffline = false;
      dismissed = false;
      mode = "online";
      hideTimer = setTimeout(() => {
        mode = null;
        hideTimer = null;
      }, 3200);
    };

    window.addEventListener("offline", handleOffline);
    window.addEventListener("online", handleOnline);

    return () => {
      clearHideTimer();
      mq.removeEventListener("change", onMotion);
      window.removeEventListener("offline", handleOffline);
      window.removeEventListener("online", handleOnline);
    };
  });

  function dismiss(): void {
    clearHideTimer();
    dismissed = true;
    if (mode === "online") mode = null;
  }
</script>

{#if mode !== null && !dismissed}
  <div
    class={{ "offline-toast": true, online: mode === "online" }}
    role="status"
    aria-live="polite"
    transition:fly={{ y: -14, duration: reduced ? 0 : 220, easing: cubicOut }}
  >
    <span class="toast-icon" aria-hidden="true">
      <Icon name={mode === "offline" ? "wifi-off" : "wifi"} size={16} />
    </span>
    <div class="toast-copy">
      <strong>{mode === "offline" ? "You're offline" : "Back online"}</strong>
      <span>
        {mode === "offline"
          ? "Streaming is unavailable — local library still works."
          : "Internet connection restored."}
      </span>
    </div>
    <button
      type="button"
      class="toast-close"
      aria-label="Dismiss notification"
      title="Dismiss"
      onclick={dismiss}
    >
      <Icon name="x" size={14} />
    </button>
  </div>
{/if}

<style>
  .offline-toast {
    position: fixed;
    top: 62px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 90;
    display: flex;
    align-items: center;
    gap: 11px;
    max-width: min(440px, calc(100vw - 32px));
    padding: 10px 12px 10px 14px;
    border-radius: 999px;
    background: rgba(14, 30, 48, 0.94);
    border: 1px solid rgba(255, 166, 128, 0.38);
    box-shadow:
      0 14px 36px rgba(0, 8, 20, 0.58),
      inset 0 1px 0 rgba(255, 255, 255, 0.16);
    color: var(--color-text-primary);
  }

  .offline-toast.online {
    border-color: rgba(142, 208, 255, 0.45);
  }

  .toast-icon {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    flex-shrink: 0;
    border-radius: 50%;
    background: rgba(255, 140, 120, 0.18);
    color: #ffb49a;
  }

  .offline-toast.online .toast-icon {
    background: rgba(56, 189, 248, 0.18);
    color: var(--color-sky);
  }

  .toast-copy {
    display: flex;
    flex-direction: column;
    min-width: 0;
    line-height: 1.3;
  }

  .toast-copy strong {
    font-size: 13px;
    font-weight: 650;
    color: var(--color-text-primary);
  }

  .toast-copy span {
    font-size: 11.5px;
    color: var(--color-text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .toast-close {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    flex-shrink: 0;
    border: none;
    border-radius: 50%;
    background: rgba(210, 235, 255, 0.08);
    color: var(--color-text-secondary);
    transition:
      background-color var(--duration-fast) ease,
      color var(--duration-fast) ease;
  }

  .toast-close:hover {
    background: rgba(210, 235, 255, 0.2);
    color: var(--color-text-primary);
  }
</style>
