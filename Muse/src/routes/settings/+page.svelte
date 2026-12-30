<script lang="ts">
  import { goto } from "$app/navigation";
  import { onMount } from "svelte";

  import PageHeader from "$lib/components/library/PageHeader.svelte";
  import LyricsSourceRow from "$lib/components/settings/LyricsSourceRow.svelte";
  import ProviderRow from "$lib/components/settings/ProviderRow.svelte";
  import Icon from "$lib/components/ui/Icon.svelte";
  import {
    setIslandAlwaysOnTop,
    setIslandFullscreenBehavior,
    setIslandLyricsVisible,
    setIslandVisible,
    type IslandFullscreenBehavior,
  } from "$lib/services/tauri/island";
  import {
    listAudioOutputDevices,
    setAudioOutputDevice,
    setGlobalHotkeysEnabled,
    setVolumeNormalization,
    type AudioOutputDevice,
  } from "$lib/services/tauri/playback";
  import {
    getDiscordRpcStatus,
    setDiscordRpc,
    type DiscordRpcStatus,
  } from "$lib/services/tauri/stats";
  import { notificationsEnabled, setNotificationsEnabled } from "$lib/services/windows";
  import {
    initLyricsSettings,
    lyricsSettings,
    moveSource,
    reorderSource,
    setInternet,
    setPill,
    toggleSource,
  } from "$lib/stores/lyrics.svelte";
  import {
    loadProviders,
    providersStore,
    removeProvider,
    saveProviderConfig,
    testProvider,
  } from "$lib/stores/providers.svelte";
  import {
    MUSE_GITHUB_AUTHOR_URL,
    MUSE_GITHUB_REPO_URL,
    openGithubLink,
  } from "$lib/services/tauri/updates";
  import { spotifyImport, startSpotifyImport } from "$lib/stores/spotifyImport.svelte";
  import {
    openUpdatePopup,
    runUpdateCheck,
    setAutoCheckUpdates,
    updatesStore,
  } from "$lib/stores/updates.svelte";

  const VISIBLE_KEY = "spot.dynamicIsland.visible";
  const ON_TOP_KEY = "spot.dynamicIsland.alwaysOnTop";
  const FULLSCREEN_KEY = "spot.dynamicIsland.fullscreenBehavior";
  const REDUCE_BLUR_KEY = "spot.appearance.reduceBlur";
  const DISABLE_BLEND_KEY = "spot.appearance.disableBlend";
  const NORM_KEY = "spot.audio.normalization";
  const OUTPUT_DEVICE_KEY = "spot.audio.outputDevice";
  const HOTKEYS_KEY = "spot.audio.globalHotkeys";
  const DISCORD_ENABLED_KEY = "spot.discord.enabled";
  const DISCORD_CLIENT_ID_KEY = "spot.discord.clientId";

  type Tab = "all" | "audio" | "island" | "integrations" | "lyrics" | "appearance" | "about";
  const tabs: { id: Tab; label: string }[] = [
    { id: "all", label: "All" },
    { id: "audio", label: "Audio & Controls" },
    { id: "island", label: "Dynamic Island" },
    { id: "integrations", label: "Streaming" },
    { id: "lyrics", label: "Lyrics" },
    { id: "appearance", label: "Appearance" },
    { id: "about", label: "Updates & About" },
  ];

  let activeTab = $state<Tab>("all");
  let islandVisible = $state(true);
  let alwaysOnTop = $state(true);
  let fullscreenBehavior = $state<IslandFullscreenBehavior>("sliver");
  let notifyOnTrack = $state(true);
  let reduceBlur = $state(false);
  let disableBlend = $state(false);
  let volumeNormalization = $state(false);
  let globalHotkeys = $state(true);
  let discordEnabled = $state(false);
  let discordClientId = $state("");
  let discordStatus = $state<DiscordRpcStatus | null>(null);
  let audioDevices = $state<AudioOutputDevice[]>([
    { id: "auto", name: "System Default", isDefault: true },
  ]);
  let selectedDevice = $state("auto");
  let loadingDevices = $state(false);
  let spotifyUrl = $state("");
  let spotifyCustomName = $state("");
  let sourcesListEl = $state<HTMLElement | null>(null);
  let dragSourceIndex = $state<number | null>(null);
  let dropSourceIndex = $state<number | null>(null);
  let activeDragCleanup: (() => void) | null = null;

  function findDropIndex(clientY: number): number | null {
    const list = sourcesListEl;
    if (!list) return null;
    const rows = Array.from(list.querySelectorAll<HTMLElement>("[data-source-index]"));
    if (rows.length === 0) return null;
    for (const row of rows) {
      const rect = row.getBoundingClientRect();
      const idx = Number(row.dataset.sourceIndex);
      if (Number.isNaN(idx)) continue;
      if (clientY < rect.top + rect.height / 2) return idx;
    }
    return Number(rows[rows.length - 1].dataset.sourceIndex);
  }

  function handleSourcePointerDragStart(index: number, event: PointerEvent): void {
    activeDragCleanup?.();
    const startY = event.clientY;
    let started = false;

    const onMove = (moveEvent: PointerEvent) => {
      if (!started) {
        if (Math.abs(moveEvent.clientY - startY) < 4) return;
        started = true;
        dragSourceIndex = index;
      }
      dropSourceIndex = findDropIndex(moveEvent.clientY);
    };

    const finish = (commit: boolean) => {
      if (commit && started && dragSourceIndex !== null) {
        const target = findDropIndex(lastClientY) ?? dropSourceIndex;
        if (target !== null && target !== dragSourceIndex) {
          reorderSource(dragSourceIndex, target);
        }
      }
      cleanup();
    };

    let lastClientY = startY;
    const onMoveTracked = (moveEvent: PointerEvent) => {
      lastClientY = moveEvent.clientY;
      onMove(moveEvent);
    };
    const onUp = () => finish(true);
    const onCancel = () => finish(false);

    const cleanup = () => {
      window.removeEventListener("pointermove", onMoveTracked);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onCancel);
      dragSourceIndex = null;
      dropSourceIndex = null;
      activeDragCleanup = null;
    };

    activeDragCleanup = cleanup;
    window.addEventListener("pointermove", onMoveTracked);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onCancel);
  }

  async function refreshAudioDevices(): Promise<void> {
    loadingDevices = true;
    try {
      const devices = await listAudioOutputDevices();
      if (devices.length > 0) audioDevices = devices;
    } catch {
      // Keep fallback default entry.
    } finally {
      loadingDevices = false;
    }
  }

  onMount(() => {
    void initLyricsSettings();
    void loadProviders();
    void refreshAudioDevices();
    try {
      islandVisible = window.localStorage.getItem(VISIBLE_KEY) !== "0";
      alwaysOnTop = window.localStorage.getItem(ON_TOP_KEY) !== "0";
      const savedFs = window.localStorage.getItem(FULLSCREEN_KEY);
      if (savedFs === "sliver" || savedFs === "hide" || savedFs === "show") {
        fullscreenBehavior = savedFs;
      }
      notifyOnTrack = notificationsEnabled();
      reduceBlur = window.localStorage.getItem(REDUCE_BLUR_KEY) === "1";
      disableBlend = window.localStorage.getItem(DISABLE_BLEND_KEY) === "1";
      volumeNormalization = window.localStorage.getItem(NORM_KEY) === "1";
      globalHotkeys = window.localStorage.getItem(HOTKEYS_KEY) !== "0";
      selectedDevice = window.localStorage.getItem(OUTPUT_DEVICE_KEY) || "auto";
      discordEnabled = window.localStorage.getItem(DISCORD_ENABLED_KEY) === "1";
      discordClientId = window.localStorage.getItem(DISCORD_CLIENT_ID_KEY) || "";
    } catch {
      // Keep defaults when storage is unavailable.
    }
    void getDiscordRpcStatus()
      .then((s) => {
        discordStatus = s;
      })
      .catch(() => {});
    applyAppearance();
    return () => activeDragCleanup?.();
  });

  function toggleNormalization(): void {
    volumeNormalization = !volumeNormalization;
    try {
      window.localStorage.setItem(NORM_KEY, volumeNormalization ? "1" : "0");
    } catch {}
    void setVolumeNormalization(volumeNormalization).catch(() => {});
  }

  function toggleGlobalHotkeys(): void {
    globalHotkeys = !globalHotkeys;
    try {
      window.localStorage.setItem(HOTKEYS_KEY, globalHotkeys ? "1" : "0");
    } catch {}
    void setGlobalHotkeysEnabled(globalHotkeys).catch(() => {});
  }

  async function toggleDiscordRpc(): Promise<void> {
    discordEnabled = !discordEnabled;
    try {
      window.localStorage.setItem(DISCORD_ENABLED_KEY, discordEnabled ? "1" : "0");
    } catch {}
    try {
      discordStatus = await setDiscordRpc(discordEnabled, discordClientId);
    } catch {}
  }

  async function saveDiscordClientId(): Promise<void> {
    const cleaned = discordClientId.trim();
    discordClientId = cleaned;
    try {
      window.localStorage.setItem(DISCORD_CLIENT_ID_KEY, cleaned);
    } catch {}
    try {
      discordStatus = await setDiscordRpc(discordEnabled, cleaned);
    } catch {}
  }

  function handleOutputDeviceChange(event: Event): void {
    const next = (event.currentTarget as HTMLSelectElement).value || "auto";
    selectedDevice = next;
    try {
      window.localStorage.setItem(OUTPUT_DEVICE_KEY, next);
    } catch {}
    void setAudioOutputDevice(next === "auto" ? null : next).catch(() => {});
  }

  function applyAppearance(): void {
    document.documentElement.setAttribute("data-reduce-blur", reduceBlur ? "true" : "false");
    document.documentElement.setAttribute("data-disable-blend", disableBlend ? "true" : "false");
  }

  function show(section: Exclude<Tab, "all">): boolean {
    return activeTab === "all" || activeTab === section;
  }

  function toggleVisible(): void {
    islandVisible = !islandVisible;
    try {
      window.localStorage.setItem(VISIBLE_KEY, islandVisible ? "1" : "0");
    } catch {}
    void setIslandVisible(islandVisible).catch(() => {});
  }

  function toggleAlwaysOnTop(): void {
    alwaysOnTop = !alwaysOnTop;
    try {
      window.localStorage.setItem(ON_TOP_KEY, alwaysOnTop ? "1" : "0");
    } catch {}
    void setIslandAlwaysOnTop(alwaysOnTop).catch(() => {});
  }

  function handleFullscreenBehaviorChange(event: Event): void {
    const val = (event.currentTarget as HTMLSelectElement).value;
    if (val !== "sliver" && val !== "hide" && val !== "show") return;
    fullscreenBehavior = val;
    try {
      window.localStorage.setItem(FULLSCREEN_KEY, val);
    } catch {}
    void setIslandFullscreenBehavior(val).catch(() => {});
  }

  function toggleNotify(): void {
    notifyOnTrack = !notifyOnTrack;
    try {
      setNotificationsEnabled(notifyOnTrack);
    } catch {}
  }

  function toggleReduceBlur(): void {
    reduceBlur = !reduceBlur;
    try {
      window.localStorage.setItem(REDUCE_BLUR_KEY, reduceBlur ? "1" : "0");
    } catch {}
    applyAppearance();
  }

  function toggleDisableBlend(): void {
    disableBlend = !disableBlend;
    try {
      window.localStorage.setItem(DISABLE_BLEND_KEY, disableBlend ? "1" : "0");
    } catch {}
    applyAppearance();
  }

  const sourceById = (id: string) => lyricsSettings.catalog.find((row) => row.id === id);

  async function handleSpotifyImport(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const ok = await startSpotifyImport(spotifyUrl, spotifyCustomName);
    if (ok) {
      spotifyUrl = "";
      spotifyCustomName = "";
    }
  }
</script>

<section class="settings-page">
  <PageHeader title="Settings" />

  <div class="tabs" role="tablist" aria-label="Settings sections">
    {#each tabs as tab (tab.id)}
      <button
        type="button"
        role="tab"
        aria-selected={activeTab === tab.id}
        class={{ tab: true, active: activeTab === tab.id }}
        onclick={() => (activeTab = tab.id)}
      >
        {tab.label}
      </button>
    {/each}
  </div>

  {#if show("audio")}
    <section class="group" aria-labelledby="sec-audio">
      <header class="group-head">
        <h2 id="sec-audio">Audio &amp; Controls</h2>
      </header>

      <div class="row">
        <div class="copy">
          <span class="label">Audio output device</span>
          <span class="hint">Select speaker, headset, or DAC.</span>
        </div>
        <div class="device-picker">
          <select
            class="glass-select"
            aria-label="Audio output device"
            value={selectedDevice}
            onchange={handleOutputDeviceChange}
          >
            {#each audioDevices as dev (dev.id)}
              <option value={dev.id}>
                {dev.name}{dev.id !== "auto" && dev.isDefault ? " (Default)" : ""}
              </option>
            {/each}
          </select>
          <button
            type="button"
            class={{ "icon-refresh": true, spinning: loadingDevices }}
            aria-label="Refresh audio devices"
            title="Refresh audio devices"
            onclick={() => void refreshAudioDevices()}
          >
            <Icon name="refresh" size={14} />
          </button>
        </div>
      </div>

      <div class="row">
        <div class="copy">
          <span class="label">Volume normalization</span>
          <span class="hint">Balance volume across local and streaming tracks.</span>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={volumeNormalization}
          aria-label="Volume normalization"
          class={{ toggle: true, on: volumeNormalization }}
          onclick={toggleNormalization}
        >
          <span class="knob"></span>
        </button>
      </div>

      <div class="row">
        <div class="copy">
          <span class="label">Global hotkeys</span>
          <span class="hint">Ctrl+Alt + Space / Arrows / L when unfocused.</span>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={globalHotkeys}
          aria-label="Global hotkeys"
          class={{ toggle: true, on: globalHotkeys }}
          onclick={toggleGlobalHotkeys}
        >
          <span class="knob"></span>
        </button>
      </div>

      <div class="row">
        <div class="copy">
          <span class="label">Discord Rich Presence</span>
          <span class="hint">
            Show currently playing track on Discord.
            {#if discordStatus && discordEnabled}
              <strong class={{ "rpc-state": true, connected: discordStatus.connected }}>
                · {discordStatus.message}
              </strong>
            {/if}
          </span>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={discordEnabled}
          aria-label="Discord Rich Presence"
          class={{ toggle: true, on: discordEnabled }}
          onclick={() => void toggleDiscordRpc()}
        >
          <span class="knob"></span>
        </button>
      </div>

      {#if discordEnabled}
        <div class="row">
          <div class="copy">
            <span class="label">Discord Application ID</span>
            <span class="hint">Optional custom Discord App ID.</span>
          </div>
          <div class="rpc-id-form">
            <input
              type="text"
              class="glass-input"
              placeholder="Default Muse App ID"
              bind:value={discordClientId}
              onkeydown={(e) => {
                if (e.key === "Enter") void saveDiscordClientId();
              }}
            />
            <button type="button" class="pill-btn" onclick={() => void saveDiscordClientId()}>
              Apply
            </button>
          </div>
        </div>
      {/if}
    </section>
  {/if}

  {#if show("island")}
    <section class="group" aria-labelledby="sec-island">
      <header class="group-head">
        <h2 id="sec-island">Dynamic Island</h2>
      </header>

      <div class="row">
        <div class="copy">
          <span class="label">Show Dynamic Island</span>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={islandVisible}
          aria-label="Show Dynamic Island"
          class={{ toggle: true, on: islandVisible }}
          onclick={toggleVisible}
        >
          <span class="knob"></span>
        </button>
      </div>

      <div class="row">
        <div class="copy">
          <span class="label">Singalong lyrics</span>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={lyricsSettings.pill}
          aria-label="Singalong lyrics"
          class={{ toggle: true, on: lyricsSettings.pill }}
          disabled={!islandVisible}
          onclick={() => {
            const next = !lyricsSettings.pill;
            setPill(next);
            void setIslandLyricsVisible(next).catch(() => {});
          }}
        >
          <span class="knob"></span>
        </button>
      </div>

      <div class="row">
        <div class="copy">
          <span class="label">Always on top</span>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={alwaysOnTop}
          aria-label="Always on top"
          class={{ toggle: true, on: alwaysOnTop }}
          disabled={!islandVisible}
          onclick={toggleAlwaysOnTop}
        >
          <span class="knob"></span>
        </button>
      </div>

      <div class="row">
        <div class="copy">
          <span class="label">Fullscreen behavior</span>
        </div>
        <select
          class="glass-select"
          aria-label="Fullscreen behavior"
          value={fullscreenBehavior}
          disabled={!islandVisible}
          onchange={handleFullscreenBehaviorChange}
        >
          <option value="sliver">Tuck to sliver</option>
          <option value="hide">Hide completely</option>
          <option value="show">Keep visible</option>
        </select>
      </div>

      <div class="row">
        <div class="copy">
          <span class="label">Track notifications</span>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={notifyOnTrack}
          aria-label="Now-playing notifications"
          class={{ toggle: true, on: notifyOnTrack }}
          onclick={toggleNotify}
        >
          <span class="knob"></span>
        </button>
      </div>
    </section>
  {/if}

  {#if show("integrations")}
    <section class="group" aria-labelledby="sec-integrations">
      <header class="group-head">
        <h2 id="sec-integrations">Streaming</h2>
      </header>

      <div class="provider-list">
        {#each providersStore.catalog as info (info.id)}
          <ProviderRow
            {info}
            config={providersStore.configs[info.id] ?? null}
            isLoading={providersStore.loading}
            onSave={async (baseUrl, username, secret) => saveProviderConfig(info.id, baseUrl, username, secret)}
            onTest={async () => testProvider(info.id)}
            onRemove={async () => removeProvider(info.id)}
            isYouTubeMusic={info.id === "youtube-music"}
            error={providersStore.errorsByProvider[info.id] ?? null}
          />
        {:else}
          <p class="empty-note">Loading providers…</p>
        {/each}
      </div>

      <div class="spotify-import">
        <div class="import-head">
          <h3>Import playlist from Spotify</h3>
          <p>Paste a public Spotify playlist URL.</p>
        </div>

        <form class="import-form" onsubmit={(e) => void handleSpotifyImport(e)}>
          <div class="import-fields">
            <input
              type="url"
              class="glass-input"
              placeholder="https://open.spotify.com/playlist/..."
              aria-label="Public Spotify playlist URL"
              bind:value={spotifyUrl}
              disabled={spotifyImport.importing}
              required
            />
            <input
              type="text"
              class="glass-input name-input"
              placeholder="Custom playlist name (optional)"
              aria-label="Custom playlist name"
              maxlength="120"
              bind:value={spotifyCustomName}
              disabled={spotifyImport.importing}
            />
          </div>
          <button
            type="submit"
            class="import-btn"
            disabled={spotifyImport.importing || !spotifyUrl.trim()}
          >
            {spotifyImport.importing ? "Importing…" : "Import playlist"}
          </button>
        </form>

        {#if spotifyImport.importing}
          <div class="import-progress" role="status">
            <div class="progress-meta">
              <span>
                {#if spotifyImport.progress}
                  Importing “{spotifyImport.progress.playlistName}”… ({spotifyImport.progress.processed} / {spotifyImport.progress.total})
                {:else}
                  Fetching Spotify playlist metadata…
                {/if}
              </span>
              {#if spotifyImport.progress && spotifyImport.progress.total > 0}
                <span class="progress-pct">
                  {Math.round((spotifyImport.progress.processed / spotifyImport.progress.total) * 100)}%
                </span>
              {/if}
            </div>
            <div class="progress-track">
              <div
                class={{ "progress-fill": true, indeterminate: !spotifyImport.progress }}
                style={spotifyImport.progress && spotifyImport.progress.total > 0
                  ? `width: ${Math.min(100, Math.round((spotifyImport.progress.processed / spotifyImport.progress.total) * 100))}%`
                  : undefined}
              ></div>
            </div>
          </div>
        {/if}

        {#if spotifyImport.error}
          <p class="import-error" role="alert">{spotifyImport.error}</p>
        {/if}

        {#if spotifyImport.result}
          <div class="import-success" role="status">
            <div class="import-summary">
              <strong>Imported “{spotifyImport.result.playlistName}”</strong>
              <span>
                {spotifyImport.result.matchedLocal + spotifyImport.result.matchedStreaming} of {spotifyImport.result.totalFound} tracks added
                ({spotifyImport.result.matchedLocal} local · {spotifyImport.result.matchedStreaming} streaming{#if spotifyImport.result.skipped > 0} · {spotifyImport.result.skipped} skipped{/if})
                {#if spotifyImport.result.rateLimited}
                  — YouTube Music temporarily rate-limited remaining tracks.
                {/if}
              </span>
            </div>
            <button
              type="button"
              class="open-pl-btn"
              onclick={() => void goto(`/playlists/${spotifyImport.result!.playlistId}`)}
            >
              Open playlist
            </button>
          </div>
        {/if}
      </div>
    </section>
  {/if}

  {#if show("lyrics")}
    <section class="group" aria-labelledby="sec-lyrics">
      <header class="group-head">
        <h2 id="sec-lyrics">Lyrics</h2>
      </header>

      <div class="row">
        <div class="copy">
          <span class="label">Internet lyrics</span>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={lyricsSettings.internet}
          aria-label="Internet lyrics"
          class={{ toggle: true, on: lyricsSettings.internet }}
          onclick={() => setInternet(!lyricsSettings.internet)}
        >
          <span class="knob"></span>
        </button>
      </div>

      <div class="sources-wrap">
        <p class="sources-label">Source priority <span class="sources-hint">· Drag rows or use arrows to reorder</span></p>
        <div class="sources" role="list" bind:this={sourcesListEl}>
          {#each lyricsSettings.sources as entry, index (entry.id)}
            {#if sourceById(entry.id)}
              <LyricsSourceRow
                source={sourceById(entry.id)!}
                {index}
                enabled={entry.enabled}
                isFirst={index === 0}
                isLast={index === lyricsSettings.sources.length - 1}
                locked={!lyricsSettings.internet}
                dragging={dragSourceIndex === index}
                dropBefore={dropSourceIndex === index && dragSourceIndex !== null && dragSourceIndex > index}
                dropAfter={dropSourceIndex === index && dragSourceIndex !== null && dragSourceIndex < index}
                onToggle={() => toggleSource(entry.id)}
                onMoveUp={() => moveSource(entry.id, -1)}
                onMoveDown={() => moveSource(entry.id, 1)}
                onPointerDragStart={handleSourcePointerDragStart}
              />
            {/if}
          {/each}
        </div>
      </div>
    </section>
  {/if}

  {#if show("appearance")}
    <section class="group" aria-labelledby="sec-appearance">
      <header class="group-head">
        <h2 id="sec-appearance">Appearance</h2>
      </header>

      <div class="row">
        <div class="copy">
          <span class="label">Reduce blur</span>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={reduceBlur}
          aria-label="Reduce blur"
          class={{ toggle: true, on: reduceBlur }}
          onclick={toggleReduceBlur}
        >
          <span class="knob"></span>
        </button>
      </div>

      <div class="row">
        <div class="copy">
          <span class="label">Solid glass fallback</span>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={disableBlend}
          aria-label="Solid glass fallback"
          class={{ toggle: true, on: disableBlend }}
          onclick={toggleDisableBlend}
        >
          <span class="knob"></span>
        </button>
      </div>
    </section>
  {/if}

  {#if show("about")}
    <section class="group" aria-labelledby="sec-about">
      <header class="group-head">
        <h2 id="sec-about">Updates &amp; About</h2>
      </header>

      <div class="row">
        <div class="copy">
          <span class="label">Check for updates on launch</span>
          <span class="hint">Checks GitHub Releases in the background without interrupting playback.</span>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={updatesStore.autoCheck}
          aria-label="Check for updates on launch"
          class={{ toggle: true, on: updatesStore.autoCheck }}
          onclick={() => setAutoCheckUpdates(!updatesStore.autoCheck)}
        >
          <span class="knob"></span>
        </button>
      </div>

      <div class="row">
        <div class="copy">
          <span class="label">Muse v{updatesStore.result?.currentVersion ?? "0.1.1"}</span>
          {#if updatesStore.checking}
            <span class="hint">Checking GitHub Releases…</span>
          {:else if updatesStore.error}
            <span class="hint update-error">{updatesStore.error}</span>
          {:else if updatesStore.result?.updateAvailable}
            <span class="hint update-available">
              Update available: v{updatesStore.result.latestVersion}
            </span>
          {:else if updatesStore.result}
            <span class="hint">You’re on the latest version.</span>
          {:else}
            <span class="hint">Open source under GPL-3.0.</span>
          {/if}
        </div>
        <div class="about-actions">
          {#if updatesStore.result?.updateAvailable}
            <button type="button" class="pill-btn" onclick={openUpdatePopup}>
              View update
            </button>
          {/if}
          <button
            type="button"
            class="pill-btn"
            disabled={updatesStore.checking}
            onclick={() => void runUpdateCheck({ silent: false, forceOpen: true })}
          >
            {updatesStore.checking ? "Checking…" : "Check now"}
          </button>
        </div>
      </div>

      <div class="row">
        <div class="copy">
          <span class="label">Created by GusJoko</span>
          <span class="hint">github.com/GusJoko</span>
        </div>
        <div class="about-actions">
          <button
            type="button"
            class="pill-btn link-pill"
            onclick={() => void openGithubLink(MUSE_GITHUB_AUTHOR_URL).catch(() => {})}
          >
            <Icon name="external-link" size={13} />
            <span>GitHub @GusJoko</span>
          </button>
          <button
            type="button"
            class="pill-btn link-pill"
            onclick={() => void openGithubLink(MUSE_GITHUB_REPO_URL).catch(() => {})}
          >
            <Icon name="external-link" size={13} />
            <span>Repository</span>
          </button>
        </div>
      </div>
    </section>
  {/if}

  {#if activeTab === "all"}
    <footer class="about-foot">
      <span>Muse v{updatesStore.result?.currentVersion ?? "0.1.1"} · GPL-3.0 · Created by</span>
      <button
        type="button"
        class="foot-link"
        onclick={() => void openGithubLink(MUSE_GITHUB_AUTHOR_URL).catch(() => {})}
      >
        github.com/GusJoko
      </button>
    </footer>
  {/if}
</section>

<style>
  .settings-page {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
    max-width: 820px;
    padding-right: var(--space-2);
  }

  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .tab {
    height: 32px;
    padding: 0 14px;
    border-radius: 999px;
    border: 1px solid rgba(220, 240, 255, 0.2);
    background: rgba(190, 222, 255, 0.1);
    color: var(--color-text-secondary);
    font-size: 12.5px;
    font-weight: 600;
    transition:
      background-color var(--duration-fast) ease,
      color var(--duration-fast) ease;
  }

  .tab:hover {
    background: rgba(210, 235, 255, 0.18);
    color: var(--color-text-primary);
  }

  .tab.active {
    border-color: transparent;
    background: var(--color-accent);
    color: var(--color-accent-ink);
  }

  .group {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 18px 20px;
    border-radius: var(--radius-md);
    border: 1px solid rgba(220, 240, 255, 0.16);
    background: rgba(14, 34, 56, 0.56);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.08);
  }

  .group-head {
    margin-bottom: 10px;
  }

  .group-head h2 {
    font-size: 16px;
    font-weight: 650;
    letter-spacing: -0.01em;
  }

  .provider-list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .spotify-import {
    margin-top: 14px;
    padding-top: 16px;
    border-top: 1px solid rgba(220, 240, 255, 0.14);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .import-head h3 {
    font-size: 14.5px;
    font-weight: 600;
    color: var(--color-text-primary);
  }

  .import-head p {
    margin-top: 3px;
    font-size: 12.5px;
    color: var(--color-text-secondary);
    line-height: 1.45;
  }

  .import-form {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
  }

  .import-fields {
    display: flex;
    flex: 1 1 360px;
    flex-wrap: wrap;
    gap: 8px;
    min-width: 0;
  }

  .glass-input {
    flex: 2 1 240px;
    min-width: 0;
    height: 38px;
    padding: 0 14px;
    border-radius: 12px;
    border: 1px solid rgba(220, 240, 255, 0.22);
    background: rgba(8, 21, 34, 0.45);
    color: var(--color-text-primary);
    font-size: 13px;
    outline: none;
    transition:
      border-color var(--duration-fast) ease,
      background-color var(--duration-fast) ease;
  }

  .glass-input.name-input {
    flex: 1 1 160px;
  }

  .glass-input::placeholder {
    color: var(--color-text-muted);
  }

  .glass-input:focus {
    border-color: rgba(142, 208, 255, 0.55);
    background: rgba(8, 21, 34, 0.6);
  }

  .device-picker {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .glass-select {
    height: 36px;
    max-width: 260px;
    padding: 0 12px;
    border-radius: 10px;
    border: 1px solid rgba(220, 240, 255, 0.22);
    background: rgba(8, 21, 34, 0.72);
    color: var(--color-text-primary);
    font-size: 12.5px;
    outline: none;
    cursor: pointer;
  }

  .glass-select option {
    background: #0b1b2c;
    color: #f2f8ff;
  }

  .icon-refresh {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border-radius: 50%;
    border: 1px solid rgba(220, 240, 255, 0.2);
    background: rgba(190, 222, 255, 0.1);
    color: var(--color-text-secondary);
    transition:
      background-color var(--duration-fast) ease,
      color var(--duration-fast) ease;
  }

  .icon-refresh:hover {
    background: rgba(210, 235, 255, 0.2);
    color: var(--color-text-primary);
  }

  .icon-refresh.spinning :global(svg) {
    animation: settings-spin 650ms linear infinite;
  }

  @keyframes settings-spin {
    to {
      transform: rotate(360deg);
    }
  }

  .import-btn {
    height: 38px;
    padding: 0 18px;
    border: none;
    border-radius: 999px;
    background: var(--color-accent);
    color: var(--color-accent-ink);
    font-size: 13px;
    font-weight: 600;
    flex-shrink: 0;
    transition:
      transform var(--duration-fast) var(--ease-liquid),
      filter var(--duration-fast) ease;
  }

  .import-btn:hover:not(:disabled) {
    transform: scale(1.02);
    filter: brightness(1.06);
  }

  .import-btn:disabled {
    opacity: 0.48;
  }

  .import-error {
    margin: 0;
    padding: 10px 14px;
    border-radius: 12px;
    border: 1px solid rgba(255, 140, 140, 0.35);
    background: rgba(255, 100, 100, 0.14);
    color: #ffd9d9;
    font-size: 12.5px;
  }

  .import-progress {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 14px;
    border-radius: 14px;
    border: 1px solid rgba(142, 208, 255, 0.24);
    background: rgba(190, 222, 255, 0.08);
  }

  .progress-meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    font-size: 12.5px;
    color: var(--color-text-primary);
  }

  .progress-pct {
    color: var(--color-sky);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .progress-track {
    position: relative;
    height: 6px;
    border-radius: 999px;
    background: rgba(210, 235, 255, 0.14);
    overflow: hidden;
  }

  .progress-fill {
    height: 100%;
    border-radius: 999px;
    background: linear-gradient(90deg, #38bdf8, #8ed0ff);
    transition: width 180ms ease-out;
  }

  .progress-fill.indeterminate {
    width: 35%;
    animation: import-indeterminate 1.2s ease-in-out infinite;
  }

  @keyframes import-indeterminate {
    0% {
      transform: translateX(-100%);
    }
    100% {
      transform: translateX(380%);
    }
  }

  .import-success {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    padding: 12px 14px;
    border-radius: 14px;
    border: 1px solid rgba(142, 208, 255, 0.32);
    background: rgba(56, 189, 248, 0.14);
  }

  .import-summary {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 12.5px;
    color: var(--color-text-secondary);
  }

  .import-summary strong {
    font-size: 13px;
    font-weight: 600;
    color: var(--color-text-primary);
  }

  .open-pl-btn {
    height: 32px;
    padding: 0 14px;
    border-radius: 999px;
    border: 1px solid rgba(220, 240, 255, 0.28);
    background: rgba(210, 235, 255, 0.16);
    color: var(--color-text-primary);
    font-size: 12.5px;
    font-weight: 600;
    transition: background-color var(--duration-fast) ease;
  }

  .open-pl-btn:hover {
    background: rgba(210, 235, 255, 0.26);
  }

  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
    padding: 10px 0;
  }

  .row + .row {
    border-top: 1px solid rgba(220, 240, 255, 0.12);
  }

  .copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .label {
    font-size: 13.5px;
    font-weight: 500;
  }

  .hint {
    color: var(--color-text-secondary);
    font-size: 12.5px;
  }

  .empty-note {
    color: var(--color-text-secondary);
    font-size: 13px;
    padding: 6px 0;
  }

  .sources-wrap {
    margin-top: 10px;
    padding-top: 12px;
    border-top: 1px solid rgba(220, 240, 255, 0.12);
  }

  .sources-label {
    color: var(--color-text-secondary);
    font-size: 12px;
    font-weight: 600;
    margin-bottom: 6px;
  }

  .sources-hint {
    color: var(--color-text-muted);
    font-weight: 400;
  }

  .sources {
    display: flex;
    flex-direction: column;
    max-height: 360px;
    overflow-y: auto;
    padding-right: 6px;
    scrollbar-width: thin;
    scrollbar-color: rgba(210, 235, 255, 0.24) transparent;
  }

  .sources > :global(* + *) {
    border-top: 1px solid rgba(220, 240, 255, 0.1);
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

  .rpc-state {
    font-weight: 600;
    color: rgba(251, 191, 36, 0.9);
  }

  .rpc-state.connected {
    color: #7dd3fc;
  }

  .rpc-id-form {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .glass-input {
    width: 190px;
    padding: 7px 11px;
    border-radius: 10px;
    border: 1px solid rgba(200, 232, 255, 0.2);
    background: rgba(10, 24, 42, 0.56);
    color: var(--color-text-primary);
    font: inherit;
    font-size: 12.5px;
    outline: none;
  }

  .glass-input:focus {
    border-color: rgba(102, 200, 255, 0.55);
  }

  .pill-btn {
    border: 1px solid rgba(142, 208, 255, 0.32);
    border-radius: 999px;
    background: rgba(56, 189, 248, 0.2);
    color: #e0f5ff;
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    padding: 6px 13px;
    cursor: pointer;
  }

  .pill-btn:hover:not(:disabled) {
    background: rgba(56, 189, 248, 0.32);
  }

  .pill-btn:disabled {
    opacity: 0.55;
    cursor: default;
  }

  .about-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
    flex-wrap: wrap;
  }

  .link-pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .update-available {
    color: #7dd3fc;
    font-weight: 600;
  }

  .update-error {
    color: #fca5a5;
  }

  .about-foot {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 4px 4px 8px;
    font-size: 11.5px;
    color: var(--color-text-muted);
    opacity: 0.8;
  }

  .foot-link {
    border: none;
    background: transparent;
    padding: 0;
    font: inherit;
    color: var(--color-sky);
    cursor: pointer;
  }

  .foot-link:hover {
    text-decoration: underline;
  }
</style>
