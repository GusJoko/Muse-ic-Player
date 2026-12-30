<script lang="ts">
  import { onMount } from "svelte";
  import { cubicOut } from "svelte/easing";
  import { fade, scale } from "svelte/transition";

  import Icon from "$lib/components/ui/Icon.svelte";
  import {
    dismissUpdatePopup,
    openUpdateReleasePage,
    skipCurrentUpdate,
    updatesStore,
  } from "$lib/stores/updates.svelte";

  let reduced = $state(false);
  let opening = $state(false);
  let openError = $state<string | null>(null);

  const info = $derived(updatesStore.result);
  const visible = $derived(updatesStore.popupOpen && info !== null && info.updateAvailable);

  const noteLines = $derived.by(() => {
    const raw = info?.releaseNotes?.trim() ?? "";
    if (!raw) return [];
    return raw
      .split("\n")
      .map((line) => line.replace(/^#{1,6}\s*/, "").replace(/^[-*]\s+/, "• ").trim())
      .filter((line) => line.length > 0)
      .slice(0, 14);
  });

  onMount(() => {
    const mq = window.matchMedia("(prefers-reduced-motion: reduce)");
    reduced = mq.matches;
    const onMotion = (e: MediaQueryListEvent) => (reduced = e.matches);
    mq.addEventListener("change", onMotion);

    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && visible) {
        e.stopPropagation();
        dismissUpdatePopup();
      }
    };
    window.addEventListener("keydown", onKey);

    return () => {
      mq.removeEventListener("change", onMotion);
      window.removeEventListener("keydown", onKey);
    };
  });

  async function handleDownload(): Promise<void> {
    opening = true;
    openError = null;
    try {
      await openUpdateReleasePage();
      dismissUpdatePopup();
    } catch {
      openError = "Could not open GitHub in your browser.";
    } finally {
      opening = false;
    }
  }
</script>

{#if visible && info}
  <div
    class="update-backdrop"
    role="presentation"
    transition:fade={{ duration: reduced ? 0 : 160 }}
    onclick={(e) => {
      if (e.target === e.currentTarget) dismissUpdatePopup();
    }}
  >
    <div
      class="update-dialog"
      role="dialog"
      aria-modal="true"
      aria-labelledby="update-dialog-title"
      transition:scale={{ start: reduced ? 1 : 0.95, duration: reduced ? 0 : 220, easing: cubicOut }}
    >
      <header class="dialog-head">
        <div class="head-left">
          <span class="badge-icon" aria-hidden="true">
            <Icon name="download" size={18} />
          </span>
          <div class="head-copy">
            <h2 id="update-dialog-title">Muse Update Available</h2>
            <p class="version-line">
              <span>v{info.currentVersion}</span>
              <span class="arrow" aria-hidden="true">→</span>
              <strong>v{info.latestVersion}</strong>
            </p>
          </div>
        </div>
        <button
          type="button"
          class="close-btn"
          aria-label="Close update notification"
          onclick={dismissUpdatePopup}
        >
          <Icon name="x" size={15} />
        </button>
      </header>

      <div class="dialog-body">
        {#if info.releaseName && info.releaseName !== `Muse v${info.latestVersion}`}
          <p class="release-title">{info.releaseName}</p>
        {/if}

        {#if noteLines.length > 0}
          <div class="notes-box" aria-label="Release notes">
            {#each noteLines as line, idx (idx)}
              <p>{line}</p>
            {/each}
          </div>
        {:else}
          <p class="fallback-note">
            A new version of Muse is ready on GitHub Releases with improvements and fixes.
          </p>
        {/if}

        {#if openError}
          <p class="open-error" role="alert">{openError}</p>
        {/if}
      </div>

      <footer class="dialog-actions">
        <button type="button" class="skip-btn" onclick={skipCurrentUpdate}>
          Skip v{info.latestVersion}
        </button>
        <div class="primary-group">
          <button type="button" class="later-btn" onclick={dismissUpdatePopup}>Later</button>
          <button
            type="button"
            class="download-btn"
            disabled={opening}
            onclick={() => void handleDownload()}
          >
            <Icon name="external-link" size={14} />
            <span>{opening ? "Opening…" : "Update on GitHub"}</span>
          </button>
        </div>
      </footer>
    </div>
  </div>
{/if}

<style>
  .update-backdrop {
    position: fixed;
    inset: 0;
    z-index: 120;
    display: grid;
    place-items: center;
    padding: 20px;
    background: rgba(4, 11, 22, 0.56);
    backdrop-filter: blur(8px);
    -webkit-backdrop-filter: blur(8px);
  }

  .update-dialog {
    width: min(460px, 100%);
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 20px;
    border-radius: 20px;
    background: rgba(13, 30, 50, 0.96);
    border: 1px solid rgba(168, 218, 255, 0.28);
    box-shadow:
      0 24px 60px rgba(0, 8, 20, 0.68),
      inset 0 1px 0 rgba(255, 255, 255, 0.16);
    color: var(--color-text-primary);
  }

  .dialog-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
  }

  .head-left {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }

  .badge-icon {
    display: grid;
    place-items: center;
    width: 38px;
    height: 38px;
    flex-shrink: 0;
    border-radius: 12px;
    background: rgba(56, 189, 248, 0.18);
    border: 1px solid rgba(142, 208, 255, 0.28);
    color: var(--color-sky);
  }

  .head-copy h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 700;
    letter-spacing: -0.01em;
    color: var(--color-text-primary);
  }

  .version-line {
    margin: 3px 0 0;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    color: var(--color-text-secondary);
    font-variant-numeric: tabular-nums;
  }

  .version-line strong {
    color: var(--color-sky);
    font-weight: 700;
  }

  .arrow {
    opacity: 0.65;
  }

  .close-btn {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border: none;
    border-radius: 50%;
    background: rgba(210, 235, 255, 0.08);
    color: var(--color-text-secondary);
    cursor: pointer;
    transition:
      background-color var(--duration-fast) ease,
      color var(--duration-fast) ease;
  }

  .close-btn:hover {
    background: rgba(210, 235, 255, 0.2);
    color: var(--color-text-primary);
  }

  .dialog-body {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .release-title {
    margin: 0;
    font-size: 13.5px;
    font-weight: 600;
    color: var(--color-text-primary);
  }

  .notes-box {
    max-height: 190px;
    overflow-y: auto;
    padding: 12px 14px;
    border-radius: 12px;
    background: rgba(7, 18, 32, 0.62);
    border: 1px solid rgba(200, 232, 255, 0.14);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .notes-box p {
    margin: 0;
    font-size: 12.5px;
    line-height: 1.5;
    color: var(--color-text-secondary);
    word-break: break-word;
  }

  .fallback-note {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
    color: var(--color-text-secondary);
  }

  .open-error {
    margin: 0;
    font-size: 12px;
    color: #fca5a5;
  }

  .dialog-actions {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    padding-top: 2px;
  }

  .primary-group {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .skip-btn {
    border: none;
    background: transparent;
    color: var(--color-text-muted);
    font: inherit;
    font-size: 12px;
    padding: 6px 4px;
    cursor: pointer;
  }

  .skip-btn:hover {
    color: var(--color-text-secondary);
    text-decoration: underline;
  }

  .later-btn {
    height: 34px;
    padding: 0 14px;
    border-radius: 999px;
    border: 1px solid rgba(210, 235, 255, 0.22);
    background: rgba(210, 235, 255, 0.08);
    color: var(--color-text-primary);
    font: inherit;
    font-size: 12.5px;
    font-weight: 600;
    cursor: pointer;
  }

  .later-btn:hover {
    background: rgba(210, 235, 255, 0.16);
  }

  .download-btn {
    height: 34px;
    padding: 0 16px;
    border-radius: 999px;
    border: none;
    background: var(--color-accent);
    color: var(--color-accent-ink);
    font: inherit;
    font-size: 12.5px;
    font-weight: 650;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
  }

  .download-btn:hover:not(:disabled) {
    filter: brightness(1.08);
  }

  .download-btn:disabled {
    opacity: 0.6;
    cursor: default;
  }
</style>
