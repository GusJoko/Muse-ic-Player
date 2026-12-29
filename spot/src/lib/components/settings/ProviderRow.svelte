<script lang="ts">
  import type { ProviderInfo, ProviderConfigView } from "$lib/types/providers";

  let {
    info,
    config,
    onSave,
    onTest,
    onRemove,
    isLoading,
    error,
    isYouTubeMusic,
  }: {
    info: ProviderInfo;
    config: ProviderConfigView | null;
    onSave: (baseUrl: string | null, username: string | null, secret: string | null) => Promise<void>;
    onTest: () => Promise<string | null>;
    onRemove: () => Promise<void>;
    isLoading: boolean;
    error: string | null;
    isYouTubeMusic: boolean;
  } = $props();

  let baseUrlDraft = $state("");
  let usernameDraft = $state("");
  let secretDraft = $state("");
  let cookiesDraft = $state("");
  let statusMessage = $state<string | null>(null);
  let statusKind = $state<"ok" | "error">("ok");
  let busy = $state(false);
  let lastConfigUrl = $state<string | null | undefined>(undefined);
  let lastConfigUser = $state<string | null | undefined>(undefined);

  // Sync draft fields when backend config loads or changes, without clobbering mid-edit typing.
  $effect(() => {
    const nextUrl = config?.baseUrl ?? null;
    const nextUser = config?.username ?? null;
    if (nextUrl !== lastConfigUrl || nextUser !== lastConfigUser) {
      baseUrlDraft = nextUrl ?? "";
      usernameDraft = nextUser ?? "";
      lastConfigUrl = nextUrl;
      lastConfigUser = nextUser;
    }
  });

  const displayError = $derived(error || (statusKind === "error" ? statusMessage : null));

  async function handleSave(): Promise<void> {
    busy = true;
    statusMessage = null;
    try {
      const secretArg = secretDraft.trim().length > 0 ? secretDraft.trim() : null;
      await onSave(baseUrlDraft.trim() || null, usernameDraft.trim() || null, secretArg);
      secretDraft = "";
      statusKind = "ok";
      statusMessage = "Saved";
    } catch (err) {
      statusKind = "error";
      statusMessage = err instanceof Error ? err.message : "Could not save settings";
    } finally {
      busy = false;
    }
  }

  async function handleTest(): Promise<void> {
    busy = true;
    statusMessage = null;
    try {
      const errMsg = await onTest();
      if (errMsg) {
        statusKind = "error";
        statusMessage = errMsg;
      } else {
        statusKind = "ok";
        statusMessage = "Connection OK";
      }
    } finally {
      busy = false;
    }
  }

  async function handleRemove(): Promise<void> {
    busy = true;
    statusMessage = null;
    try {
      await onRemove();
      baseUrlDraft = "";
      usernameDraft = "";
      secretDraft = "";
      statusKind = "ok";
      statusMessage = "Removed";
    } finally {
      busy = false;
    }
  }

  async function handleToggleYt(): Promise<void> {
    busy = true;
    statusMessage = null;
    try {
      if (config?.enabled) {
        await onRemove();
        cookiesDraft = "";
      } else {
        await onSave(null, null, null);
      }
    } catch (err) {
      statusKind = "error";
      statusMessage = err instanceof Error ? err.message : "Could not update provider";
    } finally {
      busy = false;
    }
  }

  async function handleSaveCookies(): Promise<void> {
    busy = true;
    statusMessage = null;
    try {
      // Import InnerTube command
      const { setCookies } = await import("$lib/services/tauri/innertube");
      await setCookies(cookiesDraft.trim());
      statusKind = "ok";
      statusMessage = "Cookies saved — InnerTube ready";
    } catch (err) {
      statusKind = "error";
      statusMessage = err instanceof Error ? err.message : "Could not set cookies";
    } finally {
      busy = false;
    }
  }
</script>

<div class="provider-card" role="group" aria-label={`Provider: ${info.name}`}>
  <div class="head">
    <div class="copy">
      <div class="title-row">
        <span class="label">{info.name}</span>
        {#if config?.enabled}
          <span class="badge active">Enabled</span>
        {:else}
          <span class="badge">Off</span>
        {/if}
      </div>
      <span class="hint">{info.description}</span>
      {#if info.note}
        <span class="note">{info.note}</span>
      {/if}
    </div>

    {#if isYouTubeMusic}
      <button
        type="button"
        role="switch"
        aria-checked={!!config?.enabled}
        aria-label={`Enable ${info.name}`}
        class={{ toggle: true, on: !!config?.enabled }}
        disabled={isLoading || busy}
        onclick={() => void handleToggleYt()}
      >
        <span class="knob"></span>
      </button>
    {/if}
  </div>

  {#if !isYouTubeMusic}
    <form
      class="fields"
      onsubmit={(e) => {
        e.preventDefault();
        void handleSave();
      }}
    >
      <label class="field span-2">
        <span>Server URL</span>
        <input
          type="url"
          placeholder="https://music.example.com"
          bind:value={baseUrlDraft}
          disabled={isLoading || busy}
          autocomplete="off"
        />
      </label>

      <label class="field">
        <span>Username <small>(optional)</small></span>
        <input
          type="text"
          placeholder="Username"
          bind:value={usernameDraft}
          disabled={isLoading || busy}
          autocomplete="off"
        />
      </label>

      <label class="field">
        <span>API key / token</span>
        <input
          type="password"
          placeholder={config?.hasSecret ? "Saved — enter to replace" : "Enter token"}
          bind:value={secretDraft}
          disabled={isLoading || busy}
          autocomplete="new-password"
        />
      </label>

      <div class="actions span-2">
        <div class="btn-group">
          <button type="submit" class="btn primary" disabled={isLoading || busy || !baseUrlDraft.trim()}>
            {busy ? "Working…" : "Save"}
          </button>
          {#if config?.enabled}
            <button type="button" class="btn" disabled={isLoading || busy} onclick={() => void handleTest()}>
              Test connection
            </button>
          {/if}
          {#if config?.baseUrl}
            <button type="button" class="btn danger" disabled={isLoading || busy} onclick={() => void handleRemove()}>
              Remove
            </button>
          {/if}
        </div>

        {#if displayError}
          <span class="status error" role="alert">{displayError}</span>
        {:else if statusMessage && statusKind === "ok"}
          <span class="status ok" role="status">{statusMessage}</span>
        {/if}
      </div>
    </form>
  {:else if config?.enabled}
    <!-- YouTube Music Cookie Input -->
    <form
      class="fields"
      onsubmit={(e) => {
        e.preventDefault();
        void handleSaveCookies();
      }}
    >
      <label class="field span-2">
        <span>YouTube Music Cookies <small>(required for streaming)</small></span>
        <textarea
          placeholder="Paste cookies here (e.g., VISITOR_INFO1_LIVE=...; CONSENT=...; SOCS=...)"
          bind:value={cookiesDraft}
          disabled={isLoading || busy}
          rows="4"
        ></textarea>
        <span class="hint-sm">
          Extract cookies from an authenticated YouTube Music session in your browser.
          Use a browser extension like "EditThisCookie" or developer tools.
        </span>
      </label>

      <div class="actions span-2">
        <div class="btn-group">
          <button type="submit" class="btn primary" disabled={isLoading || busy || !cookiesDraft.trim()}>
            {busy ? "Working…" : "Save Cookies"}
          </button>
        </div>

        {#if displayError}
          <span class="status error" role="alert">{displayError}</span>
        {:else if statusMessage && statusKind === "ok"}
          <span class="status ok" role="status">{statusMessage}</span>
        {/if}
      </div>
    </form>
  {:else if displayError}
    <span class="status error" role="alert">{displayError}</span>
  {/if}
</div>

<style>
  .provider-card {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 14px 16px;
    border-radius: 14px;
    border: 1px solid rgba(220, 240, 255, 0.18);
    background: rgba(190, 222, 255, 0.08);
  }

  .head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-4);
  }

  .copy {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }

  .title-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .label {
    font-size: 14px;
    font-weight: 600;
  }

  .badge {
    padding: 1px 8px;
    border-radius: 999px;
    border: 1px solid rgba(220, 240, 255, 0.16);
    background: rgba(190, 222, 255, 0.1);
    color: var(--color-text-secondary);
    font-size: 10.5px;
    font-weight: 600;
  }

  .badge.active {
    border-color: rgba(142, 208, 255, 0.36);
    background: rgba(56, 189, 248, 0.2);
    color: var(--color-sky);
  }

  .hint {
    color: var(--color-text-secondary);
    font-size: 12.5px;
  }

  .note {
    color: var(--color-text-muted);
    font-size: 11.5px;
  }

  .fields {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px 12px;
  }

  .span-2 {
    grid-column: 1 / -1;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .field span {
    color: var(--color-text-secondary);
    font-size: 11.5px;
    font-weight: 500;
  }

  .field small {
    color: var(--color-text-muted);
    font-weight: 400;
  }

  input {
    width: 100%;
    height: 36px;
    padding: 0 11px;
    border: 1px solid rgba(220, 240, 255, 0.2);
    border-radius: 10px;
    background: rgba(8, 21, 34, 0.45);
    font-size: 13px;
    color: var(--color-text-primary);
    transition:
      border-color var(--duration-fast) ease,
      background-color var(--duration-fast) ease;
  }

  input::placeholder,
  textarea::placeholder {
    color: var(--color-text-muted);
  }

  input:focus {
    outline: none;
    border-color: var(--color-sky);
    background: rgba(8, 21, 34, 0.62);
  }

  input:disabled {
    opacity: 0.45;
  }

  textarea {
    width: 100%;
    padding: 10px 11px;
    border: 1px solid rgba(220, 240, 255, 0.2);
    border-radius: 10px;
    background: rgba(8, 21, 34, 0.45);
    font-size: 12px;
    font-family: 'Consolas', 'Monaco', monospace;
    color: var(--color-text-primary);
    resize: vertical;
    transition:
      border-color var(--duration-fast) ease,
      background-color var(--duration-fast) ease;
  }

  textarea:focus {
    outline: none;
    border-color: var(--color-sky);
    background: rgba(8, 21, 34, 0.62);
  }

  textarea:disabled {
    opacity: 0.45;
  }

  .hint-sm {
    color: var(--color-text-muted);
    font-size: 11px;
    line-height: 1.4;
  }

  .actions {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    padding-top: 2px;
  }

  .btn-group {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .btn {
    height: 32px;
    padding: 0 14px;
    border: 1px solid rgba(220, 240, 255, 0.24);
    border-radius: 999px;
    background: rgba(190, 222, 255, 0.1);
    color: var(--color-text-primary);
    font-size: 12.5px;
    font-weight: 600;
    transition:
      background-color var(--duration-fast) ease,
      border-color var(--duration-fast) ease,
      filter var(--duration-fast) ease;
  }

  .btn:hover:not(:disabled) {
    background: rgba(210, 235, 255, 0.18);
    border-color: rgba(220, 240, 255, 0.34);
  }

  .btn.primary {
    border-color: transparent;
    background: var(--color-accent);
    color: var(--color-accent-ink);
  }

  .btn.primary:hover:not(:disabled) {
    background: var(--color-accent);
    border-color: transparent;
    filter: brightness(1.06);
  }

  .btn.danger {
    color: #ffb0a8;
    border-color: rgba(255, 140, 140, 0.32);
    background: rgba(255, 100, 100, 0.12);
  }

  .btn.danger:hover:not(:disabled) {
    background: rgba(255, 100, 100, 0.22);
    border-color: rgba(255, 140, 140, 0.45);
  }

  .btn:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .status {
    font-size: 12px;
    font-weight: 500;
  }

  .status.ok {
    color: var(--color-sky);
  }

  .status.error {
    color: #ffb4aa;
  }

  .toggle {
    position: relative;
    width: 44px;
    height: 24px;
    flex-shrink: 0;
    padding: 0;
    border: 1px solid rgba(220, 240, 255, 0.24);
    border-radius: 999px;
    background: rgba(190, 222, 255, 0.14);
    transition:
      background-color var(--duration-fast) ease,
      border-color var(--duration-fast) ease,
      box-shadow var(--duration-fast) ease;
  }

  .toggle:hover:not(:disabled):not(.on) {
    background: rgba(210, 235, 255, 0.22);
  }

  .toggle.on {
    border-color: rgba(142, 208, 255, 0.45);
    background: var(--color-sky-strong);
    box-shadow: 0 0 12px rgba(56, 189, 248, 0.35);
  }

  .toggle:disabled {
    opacity: 0.4;
  }

  .knob {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: #f2f8ff;
    box-shadow: 0 1px 4px rgba(0, 8, 20, 0.35);
    transition: transform 180ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .toggle.on .knob {
    transform: translateX(20px);
  }

  @media (max-width: 680px) {
    .fields {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
