<script lang="ts">
  import { page } from "$app/state";

  import Icon from "$lib/components/ui/Icon.svelte";
  import type { IconName } from "$lib/components/ui/icons";
  import { favorites } from "$lib/stores/favorites.svelte";
  import { playlists } from "$lib/stores/playlists.svelte";

  interface NavItem {
    label: string;
    href: string;
    icon: IconName;
  }

  // Deduplicated primary navigation: Search lives once in TopBar; Albums/Artists/Folders
  // live as tabs inside Library; Queue lives in the player controls; Settings sits once below.
  const navItems: NavItem[] = [
    { label: "Home", href: "/", icon: "home" },
    { label: "Library", href: "/library", icon: "grid" },
    { label: "Stats", href: "/stats", icon: "chart" },
  ];

  const isActive = (href: string) => {
    const p = page.url.pathname;
    if (href === "/") return p === "/" || p.startsWith("/streaming");
    if (href === "/library") return p === "/library" || p.startsWith("/albums") || p.startsWith("/artists");
    return p === href || p.startsWith(`${href}/`);
  };

  const path = $derived(page.url.pathname);
</script>

<aside class="sidebar" aria-label="Sidebar">
  <div class="brand" data-tauri-drag-region>
    <span class="brand-mark" aria-hidden="true">
      <svg viewBox="0 0 200 200" width="28" height="28" fill="none" xmlns="http://www.w3.org/2000/svg">
        <defs>
          <linearGradient id="muse-logo-bg" x1="18" y1="10" x2="184" y2="192" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#38bdf8" />
            <stop offset="55%" stop-color="#1f6fae" />
            <stop offset="100%" stop-color="#274a96" />
          </linearGradient>
        </defs>
        <rect x="4" y="4" width="192" height="192" rx="44" fill="url(#muse-logo-bg)" />
        <rect x="5.5" y="5.5" width="189" height="189" rx="42.5" stroke="rgba(225,244,255,0.34)" stroke-width="2" />
        <line x1="15" y1="80" x2="15" y2="120" stroke="#ffffff" stroke-opacity="0.48" stroke-width="4" stroke-linecap="round" />
        <line x1="185" y1="80" x2="185" y2="120" stroke="#ffffff" stroke-opacity="0.48" stroke-width="4" stroke-linecap="round" />
        <path
          d="M32 100 C48 66, 66 66, 82 100 C98 134, 102 134, 118 100 C134 66, 152 66, 168 100"
          stroke="#ffffff"
          stroke-width="16"
          stroke-linecap="round"
          stroke-linejoin="round"
        />
      </svg>
    </span>
    <span class="brand-name">Muse</span>
  </div>

  <nav class="primary" aria-label="Primary">
    {#each navItems as item (item.label)}
      <a
        href={item.href}
        class={{ "nav-row": true, active: isActive(item.href) }}
        aria-current={isActive(item.href) ? "page" : undefined}
      >
        <span class="nav-icon"><Icon name={item.icon} size={17} /></span>
        <span>{item.label}</span>
      </a>
    {/each}
  </nav>

  <div class="divider" aria-hidden="true"></div>

  <section class="playlists-section" aria-label="Playlists">
    <header class="section-head">
      <h2>Playlists</h2>
      <a class="icon-button" href="/playlists?new=1" aria-label="Create playlist" title="Create playlist">
        <Icon name="plus" size={15} />
      </a>
    </header>

    <ul>
      <li>
        <a href="/favorites" class={{ row: true, current: path === "/favorites" }}>
          <span class="cover liked"><Icon name="heart-filled" size={16} /></span>
          <span class="text">
            <span class="title">Liked Songs</span>
            <span class="subtitle">{favorites.ids.size} {favorites.ids.size === 1 ? "song" : "songs"}</span>
          </span>
        </a>
      </li>
      {#each playlists.items as playlist (playlist.id)}
        <li>
          <a href={`/playlists/${playlist.id}`} class={{ row: true, current: path === `/playlists/${playlist.id}` }}>
            <span class="cover"><Icon name="library" size={16} /></span>
            <span class="text">
              <span class="title">{playlist.name}</span>
              <span class="subtitle">{playlist.trackCount} {playlist.trackCount === 1 ? "song" : "songs"}</span>
            </span>
          </a>
        </li>
      {/each}
    </ul>
  </section>

  <div class="divider" aria-hidden="true"></div>

  <a
    href="/settings"
    class={{ "nav-row": true, "settings-row": true, active: path === "/settings" }}
    aria-current={path === "/settings" ? "page" : undefined}
  >
    <span class="nav-icon"><Icon name="gear" size={17} /></span>
    <span>Settings</span>
  </a>
</aside>

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    gap: 10px;
    width: var(--sidebar-width);
    min-height: 0;
    padding: 16px 12px 12px;
    border-radius: var(--radius-panel);
    background: rgba(190, 222, 255, 0.1);
    backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    -webkit-backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    border: var(--lg-border);
    box-shadow: var(--lg-shadow), var(--lg-inset);
    color: var(--color-text-primary);
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 4px 10px 8px;
  }

  .brand-mark {
    display: grid;
    place-items: center;
    flex-shrink: 0;
    filter: drop-shadow(0 4px 10px rgba(8, 21, 34, 0.35));
  }

  .brand-name {
    font-size: 19px;
    font-weight: 500;
    letter-spacing: -0.01em;
    color: var(--color-text-primary);
  }

  .primary {
    display: flex;
    flex-direction: column;
    gap: 4px;
    flex: 0 0 auto;
  }

  .nav-row {
    display: flex;
    align-items: center;
    gap: 11px;
    width: 100%;
    padding: 9px 12px;
    border-radius: 12px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--color-text-secondary);
    font-size: 14px;
    font-weight: 500;
    line-height: 1.3;
    text-align: left;
    transition:
      background-color var(--duration-fast) ease,
      border-color var(--duration-fast) ease,
      color var(--duration-fast) ease;
  }

  .nav-row:hover {
    background: rgba(210, 235, 255, 0.1);
    color: var(--color-text-primary);
  }

  .nav-row.active {
    background: rgba(210, 235, 255, 0.16);
    border-color: rgba(220, 240, 255, 0.2);
    color: var(--color-text-primary);
    font-weight: 600;
  }

  .nav-row.active .nav-icon {
    color: var(--color-text-primary);
  }

  .settings-row {
    background: rgba(190, 222, 255, 0.06);
  }

  .nav-icon {
    display: grid;
    place-items: center;
    flex-shrink: 0;
  }

  .divider {
    height: 1px;
    flex: 0 0 auto;
    margin: 2px 8px;
    background: rgba(220, 240, 255, 0.14);
  }

  .playlists-section {
    display: flex;
    flex-direction: column;
    gap: 8px;
    flex: 1 1 0;
    min-height: 0;
  }

  .section-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 2px 10px 0;
  }

  .section-head h2 {
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--color-text-muted);
  }

  .icon-button {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 50%;
    border: 1px solid rgba(220, 240, 255, 0.2);
    background: rgba(190, 222, 255, 0.12);
    color: var(--color-text-primary);
    transition: background-color var(--duration-fast) ease;
  }

  .icon-button:hover {
    background: rgba(210, 235, 255, 0.22);
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0 2px 0 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
    flex: 1 1 0;
    min-height: 0;
    overflow-y: auto;
    scrollbar-width: thin;
    scrollbar-color: rgba(210, 235, 255, 0.22) transparent;
  }

  a.row {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 6px 8px;
    border-radius: 12px;
    background: transparent;
    color: var(--color-text-primary);
    text-align: left;
    transition: background-color var(--duration-fast) ease;
  }

  a.row:hover {
    background: rgba(210, 235, 255, 0.09);
  }

  a.row.current {
    background: rgba(210, 235, 255, 0.16);
  }

  .cover {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    flex-shrink: 0;
    border-radius: 10px;
    background: linear-gradient(135deg, rgba(31, 111, 174, 0.72), rgba(42, 143, 158, 0.72));
    color: var(--color-text-primary);
  }

  .cover.liked {
    background: linear-gradient(135deg, #38bdf8, #3b5bb5);
  }

  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .title,
  .subtitle {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .title {
    font-size: 13.5px;
    font-weight: 600;
    line-height: 1.3;
  }

  .subtitle {
    font-size: 11.5px;
    line-height: 1.3;
    color: var(--color-text-muted);
  }

  @media (max-height: 700px) {
    .nav-row {
      padding: 7px 10px;
      font-size: 13.5px;
    }
  }
</style>
