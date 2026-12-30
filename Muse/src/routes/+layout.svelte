<script lang="ts">
  import "../styles/app.css";
  import { onMount } from "svelte";

  import { goto } from "$app/navigation";
  import { page } from "$app/state";

  import Sidebar from "$lib/components/layout/Sidebar.svelte";
  import TopBar from "$lib/components/layout/TopBar.svelte";
  import NowPlaying from "$lib/components/player/NowPlaying.svelte";
  import SidePanel from "$lib/components/player/SidePanel.svelte";
  import PlaybackCapsule from "$lib/components/player/PlaybackCapsule.svelte";
  import OfflineToast from "$lib/components/ui/OfflineToast.svelte";
  import UpdatePopup from "$lib/components/ui/UpdatePopup.svelte";
  import {
    onNavigateTo,
    setIslandAlwaysOnTop,
    setIslandFullscreenBehavior,
    setIslandLyricsVisible,
    setIslandVisible,
  } from "$lib/services/tauri/island";
  import {
    nextTrack,
    pausePlayback,
    previousTrack,
    resumePlayback,
    setAudioOutputDevice,
    setGlobalHotkeysEnabled,
    setVolumeNormalization,
  } from "$lib/services/tauri/playback";
  import { setDiscordRpc } from "$lib/services/tauri/stats";
  import { initFavorites, toggleFavorite } from "$lib/stores/favorites.svelte";
  import { initLibrary } from "$lib/stores/library.svelte";
  import { initLyrics, initLyricsSettings } from "$lib/stores/lyrics.svelte";
  import { initPlayback, playerUi, playback, runPlaybackCommand } from "$lib/stores/playback.svelte";
  import { initPlaylists } from "$lib/stores/playlists.svelte";
  import { initUpdateCheck } from "$lib/stores/updates.svelte";

  let { children } = $props();
  const isIsland = $derived(page.url.pathname === "/island");

  let cleanups: Array<() => void> = [];

  // Global desktop shortcuts: space play/pause, arrows prev/next, L like, Esc close panel.
  $effect(() => {
    if (isIsland) return;
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement | null;
      if (e.key === "Escape" && playerUi.sidePanel) {
        playerUi.sidePanel = null;
        playerUi.sidePanelExpanded = false;
        return;
      }
      if (
        t &&
        (t.tagName === "INPUT" ||
          t.tagName === "TEXTAREA" ||
          t.tagName === "BUTTON" ||
          t.tagName === "A" ||
          t.isContentEditable)
      ) {
        return;
      }
      if (e.metaKey || e.ctrlKey || e.altKey) return;
      const st = playback.state;
      if (e.key === " ") {
        e.preventDefault();
        if (st.trackId === null) return;
        void runPlaybackCommand(() => (st.status === "playing" ? pausePlayback() : resumePlayback()));
      } else if (e.key === "ArrowRight") {
        void runPlaybackCommand(nextTrack);
      } else if (e.key === "ArrowLeft") {
        void runPlaybackCommand(previousTrack);
      } else if (e.key.toLowerCase() === "l" && st.trackId !== null) {
        void toggleFavorite(st.trackId);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  onMount(() => {
    void initPlayback();
    void initLyricsSettings();
    void initLyrics({ allowNetwork: !isIsland });
    // RAM optimization: keep the lightweight Dynamic Island WebView free of the full
    // SQLite library, playlists, and favorites stores (island fetches only active track art).
    if (isIsland) return;
    void initLibrary();
    void initPlaylists();
    void initFavorites();
    cleanups.push(initUpdateCheck());
    // Restore saved Appearance & Performance flags on boot (not only when Settings opens).
    try {
      const reduceBlur = window.localStorage.getItem("spot.appearance.reduceBlur") === "1";
      const disableBlend = window.localStorage.getItem("spot.appearance.disableBlend") === "1";
      document.documentElement.setAttribute("data-reduce-blur", reduceBlur ? "true" : "false");
      document.documentElement.setAttribute("data-disable-blend", disableBlend ? "true" : "false");
    } catch {}
    // Restore saved Audio & Global Hotkeys preferences on boot.
    try {
      const normalize = window.localStorage.getItem("spot.audio.normalization") === "1";
      const outputDevice = window.localStorage.getItem("spot.audio.outputDevice") || "auto";
      const globalHotkeys = window.localStorage.getItem("spot.audio.globalHotkeys") !== "0";
      const discordEnabled = window.localStorage.getItem("spot.discord.enabled") === "1";
      const discordClientId = window.localStorage.getItem("spot.discord.clientId") || "";
      void setVolumeNormalization(normalize).catch(() => {});
      void setAudioOutputDevice(outputDevice === "auto" ? null : outputDevice).catch(() => {});
      void setGlobalHotkeysEnabled(globalHotkeys).catch(() => {});
      if (discordEnabled) {
        void setDiscordRpc(true, discordClientId).catch(() => {});
      }
    } catch {}
    // Lazy Dynamic Island boot: only spawn/show when enabled.
    try {
      const islandVisible = window.localStorage.getItem("spot.dynamicIsland.visible") !== "0";
      const islandOnTop = window.localStorage.getItem("spot.dynamicIsland.alwaysOnTop") !== "0";
      const islandLyrics = window.localStorage.getItem("spot.lyrics.pill") !== "0";
      const savedFs = window.localStorage.getItem("spot.dynamicIsland.fullscreenBehavior");
      const fsBehavior =
        savedFs === "hide" || savedFs === "show" || savedFs === "sliver" ? savedFs : "sliver";
      void setIslandAlwaysOnTop(islandOnTop).catch(() => {});
      void setIslandLyricsVisible(islandLyrics).catch(() => {});
      void setIslandFullscreenBehavior(fsBehavior).catch(() => {});
      void setIslandVisible(islandVisible).catch(() => {});
    } catch {
      void setIslandVisible(true).catch(() => {});
    }
    let unlisten: (() => void) | undefined;
    void onNavigateTo((target) => {
      if (target === "/__now_playing__") {
        playerUi.nowPlayingOpen = true;
      } else {
        void goto(target);
      }
    }).then((fn) => {
      unlisten = fn;
    });
    cleanups.push(() => unlisten?.());
    return () => cleanups.forEach((fn) => fn());
  });
</script>

{#if isIsland}
  {@render children()}
{:else}
  <div class="stage">
    <div class="window">
      <div class="ambient-orbs" aria-hidden="true"></div>

      <TopBar />
      <OfflineToast />
      <UpdatePopup />

      <div class="body">
        <Sidebar />
        <!-- Wrapper for main scroll + anchored floating pill (never overlaps Sidebar) -->
        <div class="main-column">
          <main class="content">
            {#key page.url.pathname}
              <div class="page-enter">
                {@render children()}
              </div>
            {/key}
          </main>
          <PlaybackCapsule />
        </div>
      </div>

      <!-- Full-height overlay drawer: mounted only while open so idle GPU/backdrop RAM stays zero. -->
      <div class={{ "side-panel-slot": true, open: playerUi.sidePanel !== null }}>
        {#if playerUi.sidePanel !== null}
          <SidePanel panel={playerUi.sidePanel} open={true} />
        {/if}
      </div>

      <NowPlaying open={playerUi.nowPlayingOpen} onclose={() => (playerUi.nowPlayingOpen = false)} />
    </div>
  </div>
{/if}

<style>
  .stage {
    height: 100vh;
    width: 100vw;
    overflow: hidden;
  }

  .window {
    position: relative;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    gap: 4px;
    width: 100%;
    height: 100%;
    border: none;
    border-radius: 0;
    background-color: var(--color-bg);
    background-image: var(--glass-sheen), var(--glass-window);
    overflow: hidden;
  }

  /* Pure radial-gradient ambient glow: visually identical to the 3 blurred orbs
     with zero filter:blur(110-130px) GPU rasterization passes. */
  .ambient-orbs {
    position: absolute;
    inset: 0;
    pointer-events: none;
    overflow: hidden;
    z-index: 0;
    background:
      radial-gradient(560px 560px at 14% 8%, rgba(31, 111, 174, 0.52) 0%, rgba(31, 111, 174, 0) 70%),
      radial-gradient(540px 540px at 88% 36%, rgba(42, 143, 158, 0.4) 0%, rgba(42, 143, 158, 0) 70%),
      radial-gradient(640px 480px at 48% 102%, rgba(59, 91, 181, 0.46) 0%, rgba(59, 91, 181, 0) 72%);
  }

  :global([data-reduce-blur="true"]) .ambient-orbs,
  :global([data-disable-blend="true"]) .ambient-orbs {
    opacity: 0.45;
  }

  .body {
    position: relative;
    z-index: 1;
    display: grid;
    grid-template-columns: var(--sidebar-width) minmax(0, 1fr);
    gap: 18px;
    min-height: 0;
    padding: 0 20px 14px 12px;
    margin-top: -44px;
  }

  .main-column {
    position: relative;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    padding-top: 48px;
    container-type: inline-size;
  }

  /* Full-height overlay drawer anchored to the window, not the body. */
  .side-panel-slot {
    position: absolute;
    z-index: 25;
    top: 0;
    right: 0;
    bottom: 0;
    width: min(360px, 42vw);
    pointer-events: none;
    transform: translateX(100%);
    transition: transform var(--dur-panel) var(--ease-out);
  }

  .side-panel-slot.open {
    pointer-events: auto;
    transform: translateX(0);
  }

  .content {
    flex: 1;
    min-height: 0;
    min-width: 0;
    overflow-y: auto;
    padding: 8px 8px calc(var(--capsule-height) + 40px) 4px;
    scrollbar-width: thin;
    scrollbar-color: rgba(210, 235, 255, 0.22) transparent;
  }

  .page-enter {
    min-height: 100%;
    animation: page-in 300ms var(--ease-liquid) both;
  }

  @keyframes page-in {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }

  @media (max-width: 1080px) {
    .window {
      --sidebar-width: 212px;
    }
  }

  @media (max-width: 820px) {
    .body {
      column-gap: 12px;
      padding: 4px 14px 12px 12px;
      margin-top: 0;
    }
    .main-column {
      padding-top: 0;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .side-panel-slot {
      transition: none;
    }
  }
</style>
