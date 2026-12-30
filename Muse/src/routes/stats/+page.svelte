<script lang="ts">
  import { goto } from "$app/navigation";
  import { onMount } from "svelte";

  import PageHeader from "$lib/components/library/PageHeader.svelte";
  import Icon from "$lib/components/ui/Icon.svelte";
  import {
    clearListeningStats,
    getListeningStats,
    onListeningStatsChanged,
    type HistoryEventStat,
    type ListeningSummary,
    type TopTrackStat,
  } from "$lib/services/tauri/stats";
  import { playTrack } from "$lib/services/tauri/playback";
  import { providerPlay } from "$lib/services/tauri/providers";
  import { runPlaybackCommand } from "$lib/stores/playback.svelte";

  let period = $state<"month" | "all">("month");
  let summary = $state<ListeningSummary | null>(null);
  let loading = $state(true);
  let clearing = $state(false);
  let confirmClear = $state(false);

  async function loadStats(): Promise<void> {
    loading = true;
    try {
      summary = await getListeningStats(period);
    } catch {
      summary = null;
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void loadStats();
    let unlisten: (() => void) | undefined;
    void onListeningStatsChanged(() => {
      void loadStats();
    }).then((fn) => {
      unlisten = fn;
    });
    const onRefresh = () => void loadStats();
    window.addEventListener("muse:refresh", onRefresh);
    return () => {
      unlisten?.();
      window.removeEventListener("muse:refresh", onRefresh);
    };
  });

  function switchPeriod(next: "month" | "all"): void {
    if (period === next) return;
    period = next;
    confirmClear = false;
    void loadStats();
  }

  function formatDurationTotal(ms: number): string {
    if (ms <= 0) return "0s";
    if (ms < 60_000) return `${Math.max(1, Math.round(ms / 1000))}s`;
    const mins = Math.floor(ms / 60_000);
    if (mins < 60) return `${mins} min`;
    const hours = Math.floor(mins / 60);
    const rem = mins % 60;
    return rem > 0 ? `${hours}h ${rem}m` : `${hours}h`;
  }

  function formatShortTime(ms: number): string {
    const totalSec = Math.max(0, Math.round(ms / 1000));
    const m = Math.floor(totalSec / 60);
    const s = totalSec % 60;
    return `${m}:${String(s).padStart(2, "0")}`;
  }

  function formatRelative(timestampMs: number): string {
    const diffSec = Math.max(0, Math.floor((Date.now() - timestampMs) / 1000));
    if (diffSec < 60) return "Just now";
    const diffMin = Math.floor(diffSec / 60);
    if (diffMin < 60) return `${diffMin}m ago`;
    const diffHr = Math.floor(diffMin / 60);
    if (diffHr < 24) return `${diffHr}h ago`;
    const diffDay = Math.floor(diffHr / 24);
    return `${diffDay}d ago`;
  }

  function formatMonthLabel(monthKey: string): string {
    const [y, m] = monthKey.split("-").map(Number);
    if (!y || !m) return monthKey;
    return new Date(Date.UTC(y, m - 1, 1)).toLocaleDateString("en-US", {
      month: "long",
      year: "numeric",
      timeZone: "UTC",
    });
  }

  async function playStatTrack(item: TopTrackStat | HistoryEventStat): Promise<void> {
    if (item.provider && item.externalId) {
      await runPlaybackCommand(() =>
        providerPlay(item.provider!, {
          id: item.externalId!,
          title: item.title,
          artist: item.artist,
          album: item.album,
          durationMs: "durationMs" in item ? item.durationMs : null,
          thumbnailUrl: item.thumbnailUrl,
        }),
      );
      return;
    }
    if (item.trackId && item.trackId > 0) {
      await runPlaybackCommand(() => playTrack(item.trackId!));
    }
  }

  function searchArtist(name: string): void {
    void goto(`/search?q=${encodeURIComponent(name)}`);
  }

  async function handleClear(): Promise<void> {
    if (!confirmClear) {
      confirmClear = true;
      return;
    }
    clearing = true;
    try {
      await clearListeningStats();
      confirmClear = false;
      await loadStats();
    } finally {
      clearing = false;
    }
  }

  const completionRate = $derived.by(() => {
    if (!summary) return 0;
    const total = summary.totalPlays + summary.skipCount;
    if (total === 0) return 0;
    return Math.round((summary.completedPlays / total) * 100);
  });

  const topArtistName = $derived(summary?.topArtists[0]?.artist ?? "—");
</script>

<section class="stats-page">
  <div class="header-row">
    <PageHeader
      title="Listening Stats"
      subtitle={summary
        ? period === "month"
          ? formatMonthLabel(summary.monthKey)
          : "All Time"
        : ""}
    />

    <div class="header-controls">
      <div class="period-tabs" role="tablist" aria-label="Stats time period">
        <button
          type="button"
          role="tab"
          aria-selected={period === "month"}
          class={{ tab: true, active: period === "month" }}
          onclick={() => switchPeriod("month")}
        >
          This Month
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={period === "all"}
          class={{ tab: true, active: period === "all" }}
          onclick={() => switchPeriod("all")}
        >
          All Time
        </button>
      </div>

      {#if summary && (summary.totalPlays > 0 || summary.skipCount > 0)}
        <button
          type="button"
          class={{ "clear-btn": true, danger: confirmClear }}
          disabled={clearing}
          onclick={() => void handleClear()}
        >
          {confirmClear ? "Confirm clear?" : "Reset"}
        </button>
      {/if}
    </div>
  </div>

  {#if loading && !summary}
    <div class="empty-card">Loading your listening stats…</div>
  {:else if !summary || (summary.totalPlays === 0 && summary.recentHistory.length === 0)}
    <div class="empty-card">
      <span class="empty-icon"><Icon name="chart" size={28} /></span>
      <h3>No listening history yet</h3>
      <p>Play a few songs to see your stats here.</p>
    </div>
  {:else}
    <div class="kpi-grid">
      <article class="kpi-card">
        <span class="kpi-label">Listening Time</span>
        <strong class="kpi-value">{formatDurationTotal(summary.totalListenMs)}</strong>
        <span class="kpi-sub">{summary.uniqueTracks} unique {summary.uniqueTracks === 1 ? "song" : "songs"}</span>
      </article>
      <article class="kpi-card">
        <span class="kpi-label">Songs Played</span>
        <strong class="kpi-value">{summary.totalPlays}</strong>
        <span class="kpi-sub">{summary.completedPlays} completed</span>
      </article>
      <article class="kpi-card">
        <span class="kpi-label">Completion Rate</span>
        <strong class="kpi-value">{completionRate}%</strong>
        <span class="kpi-sub">{summary.skipCount} early {summary.skipCount === 1 ? "skip" : "skips"}</span>
      </article>
      <article class="kpi-card">
        <span class="kpi-label">Top Artist</span>
        <strong class="kpi-value truncate" title={topArtistName}>{topArtistName}</strong>
        <span class="kpi-sub">
          {summary.topArtists[0]
            ? `${summary.topArtists[0].playCount} plays · ${formatDurationTotal(summary.topArtists[0].totalListenMs)}`
            : "Keep listening"}
        </span>
      </article>
    </div>

    <div class="two-col">
      <section class="panel" aria-labelledby="top-tracks-heading">
        <header class="panel-head">
          <h2 id="top-tracks-heading">Top Tracks</h2>
          <span class="panel-meta">{summary.topTracks.length} songs</span>
        </header>
        {#if summary.topTracks.length === 0}
          <p class="panel-empty">Finish listening to songs to rank your top tracks.</p>
        {:else}
          <ol class="rank-list">
            {#each summary.topTracks as item, idx (item.trackKey)}
              <li>
                <button type="button" class="rank-row" onclick={() => void playStatTrack(item)}>
                  <span class={{ rank: true, top3: idx < 3 }}>{idx + 1}</span>
                  <span class="thumb">
                    {#if item.thumbnailUrl}
                      <img src={item.thumbnailUrl} alt="" loading="lazy" referrerpolicy="no-referrer" />
                    {:else}
                      <Icon name="music" size={16} />
                    {/if}
                  </span>
                  <span class="meta">
                    <span class="title">{item.title}</span>
                    <span class="artist">{item.artist ?? "Unknown Artist"}</span>
                  </span>
                  <span class="metric">
                    <strong>{item.playCount}×</strong>
                    <span>{formatDurationTotal(item.totalListenMs)}</span>
                  </span>
                </button>
              </li>
            {/each}
          </ol>
        {/if}
      </section>

      <section class="panel" aria-labelledby="top-artists-heading">
        <header class="panel-head">
          <h2 id="top-artists-heading">Top Artists</h2>
          <span class="panel-meta">{summary.topArtists.length} artists</span>
        </header>
        {#if summary.topArtists.length === 0}
          <p class="panel-empty">Your top artists will appear here as you listen.</p>
        {:else}
          <ol class="rank-list">
            {#each summary.topArtists as artist, idx (artist.artist)}
              <li>
                <button type="button" class="rank-row" onclick={() => searchArtist(artist.artist)}>
                  <span class={{ rank: true, top3: idx < 3 }}>{idx + 1}</span>
                  <span class="thumb round">
                    {#if artist.thumbnailUrl}
                      <img src={artist.thumbnailUrl} alt="" loading="lazy" referrerpolicy="no-referrer" />
                    {:else}
                      <Icon name="user" size={16} />
                    {/if}
                  </span>
                  <span class="meta">
                    <span class="title">{artist.artist}</span>
                    <span class="artist">{formatDurationTotal(artist.totalListenMs)} listened</span>
                  </span>
                  <span class="metric">
                    <strong>{artist.playCount}</strong>
                    <span>{artist.playCount === 1 ? "play" : "plays"}</span>
                  </span>
                </button>
              </li>
            {/each}
          </ol>
        {/if}
      </section>
    </div>

    <section class="panel" aria-labelledby="history-heading">
      <header class="panel-head">
        <h2 id="history-heading">Listening History</h2>
        <span class="panel-meta">Latest {summary.recentHistory.length} sessions</span>
      </header>
      <ul class="history-list">
        {#each summary.recentHistory as ev (ev.id)}
          <li>
            <button type="button" class="history-row" onclick={() => void playStatTrack(ev)}>
              <span class="thumb sm">
                {#if ev.thumbnailUrl}
                  <img src={ev.thumbnailUrl} alt="" loading="lazy" referrerpolicy="no-referrer" />
                {:else}
                  <Icon name="music" size={14} />
                {/if}
              </span>
              <span class="meta">
                <span class="title">{ev.title}</span>
                <span class="artist">{ev.artist ?? "Unknown Artist"}</span>
              </span>
              <span class={{ badge: true, completed: ev.eventType === "completed", skip: ev.eventType === "skip" }}>
                {ev.eventType === "completed" ? "Completed" : ev.eventType === "skip" ? "Skipped" : "Played"}
              </span>
              <span class="dur">{formatShortTime(ev.listenedMs)}</span>
              <span class="when">{formatRelative(ev.playedAt)}</span>
            </button>
          </li>
        {/each}
      </ul>
    </section>
  {/if}
</section>

<style>
  .stats-page {
    display: flex;
    flex-direction: column;
    gap: 20px;
    padding-bottom: 32px;
  }

  .header-row {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
  }

  .header-controls {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .period-tabs {
    display: inline-flex;
    padding: 3px;
    border-radius: 999px;
    background: rgba(16, 36, 58, 0.56);
    border: 1px solid rgba(196, 228, 255, 0.16);
  }

  .tab {
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--color-text-secondary);
    font: inherit;
    font-size: 12.5px;
    font-weight: 600;
    padding: 6px 14px;
    cursor: pointer;
    transition: background-color 140ms ease, color 140ms ease;
  }

  .tab.active {
    background: rgba(56, 189, 248, 0.28);
    color: #fff;
  }

  .clear-btn {
    border: 1px solid rgba(196, 228, 255, 0.18);
    border-radius: 999px;
    background: rgba(16, 36, 58, 0.52);
    color: var(--color-text-secondary);
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    padding: 6px 12px;
    cursor: pointer;
  }

  .clear-btn:hover {
    color: #fff;
    background: rgba(210, 235, 255, 0.12);
  }

  .clear-btn.danger {
    border-color: rgba(248, 113, 113, 0.45);
    color: #fca5a5;
    background: rgba(127, 29, 29, 0.35);
  }

  .empty-card {
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 8px;
    padding: 48px 24px;
    border-radius: 18px;
    background: rgba(15, 33, 54, 0.55);
    border: 1px solid rgba(196, 228, 255, 0.14);
    color: var(--color-text-secondary);
  }

  .empty-icon {
    display: grid;
    place-items: center;
    width: 52px;
    height: 52px;
    border-radius: 16px;
    background: rgba(56, 189, 248, 0.16);
    color: var(--color-sky);
  }

  .empty-card h3 {
    margin: 4px 0 0;
    color: var(--color-text-primary);
    font-size: 17px;
  }

  .empty-card p {
    margin: 0;
    max-width: 420px;
    font-size: 13.5px;
  }

  .kpi-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 14px;
  }

  @media (max-width: 960px) {
    .kpi-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }

  .kpi-card {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 18px 20px;
    border-radius: 18px;
    background: linear-gradient(155deg, rgba(32, 72, 114, 0.42), rgba(14, 30, 50, 0.62));
    border: 1px solid rgba(196, 228, 255, 0.16);
  }

  .kpi-label {
    font-size: 11.5px;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: rgba(186, 226, 255, 0.72);
  }

  .kpi-value {
    font-size: 26px;
    font-weight: 700;
    letter-spacing: -0.02em;
    color: #fff;
  }

  .kpi-value.truncate {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    font-size: 22px;
    line-height: 1.3;
  }

  .kpi-sub {
    font-size: 12.5px;
    color: var(--color-text-secondary);
  }

  .two-col {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 16px;
  }

  @media (max-width: 960px) {
    .two-col {
      grid-template-columns: 1fr;
    }
  }

  .panel {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 18px 20px;
    border-radius: 18px;
    background: rgba(14, 31, 51, 0.58);
    border: 1px solid rgba(196, 228, 255, 0.14);
  }

  .panel-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 10px;
  }

  .panel-head h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 700;
    color: var(--color-text-primary);
  }

  .panel-meta {
    font-size: 12px;
    color: var(--color-text-muted);
  }

  .panel-empty {
    margin: 6px 0;
    font-size: 13px;
    color: var(--color-text-secondary);
  }

  .rank-list,
  .history-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .rank-list li,
  .history-list li {
    content-visibility: auto;
    contain-intrinsic-size: auto 56px;
  }

  .rank-row,
  .history-row {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 10px;
    border: 0;
    border-radius: 12px;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition: background-color 140ms ease;
  }

  .rank-row:hover,
  .history-row:hover {
    background: rgba(196, 228, 255, 0.09);
  }

  .rank {
    width: 22px;
    text-align: center;
    font-size: 13px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    color: var(--color-text-muted);
    flex-shrink: 0;
  }

  .rank.top3 {
    color: var(--color-sky);
  }

  .thumb {
    width: 40px;
    height: 40px;
    border-radius: 9px;
    overflow: hidden;
    background: rgba(56, 189, 248, 0.14);
    color: var(--color-sky);
    display: grid;
    place-items: center;
    flex-shrink: 0;
  }

  .thumb.round {
    border-radius: 50%;
  }

  .thumb.sm {
    width: 34px;
    height: 34px;
    border-radius: 8px;
  }

  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .meta {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
  }

  .title {
    font-size: 13.5px;
    font-weight: 600;
    color: var(--color-text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .artist {
    font-size: 12px;
    color: var(--color-text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .metric {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    font-size: 11.5px;
    color: var(--color-text-muted);
    flex-shrink: 0;
  }

  .metric strong {
    font-size: 13px;
    color: var(--color-text-primary);
    font-variant-numeric: tabular-nums;
  }

  .badge {
    font-size: 11px;
    font-weight: 600;
    padding: 3px 8px;
    border-radius: 999px;
    background: rgba(196, 228, 255, 0.12);
    color: var(--color-text-secondary);
    flex-shrink: 0;
  }

  .badge.completed {
    background: rgba(56, 189, 248, 0.2);
    color: #bae6fd;
  }

  .badge.skip {
    background: rgba(251, 146, 60, 0.18);
    color: #fdba74;
  }

  .dur,
  .when {
    font-size: 12px;
    color: var(--color-text-muted);
    font-variant-numeric: tabular-nums;
    flex-shrink: 0;
  }

  .when {
    min-width: 58px;
    text-align: right;
  }
</style>
