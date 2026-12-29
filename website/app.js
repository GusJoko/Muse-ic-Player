(() => {
  const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  // --- Floating Solid-Black Dynamic Island Nav Pill ---
  const liveIsland = document.getElementById("live-island");
  const islandToggle = document.getElementById("live-island-toggle");
  const islandChapterLabel = document.getElementById("island-chapter-label");

  const setIslandOpen = (open) => {
    if (!liveIsland || !islandToggle) return;
    liveIsland.classList.toggle("is-open", open);
    islandToggle.setAttribute("aria-expanded", String(open));
  };

  if (islandToggle) {
    islandToggle.addEventListener("click", () => {
      setIslandOpen(!liveIsland?.classList.contains("is-open"));
    });
  }

  document.addEventListener("pointerdown", (e) => {
    if (liveIsland && liveIsland.classList.contains("is-open") && !liveIsland.contains(e.target)) {
      setIslandOpen(false);
    }
  });

  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") setIslandOpen(false);
  });

  // --- Smooth Scroll Navigation (Lenis when available & motion permitted) ---
  let lenis = null;
  if (!reduced && window.Lenis) {
    lenis = new window.Lenis({
      duration: 1.05,
      easing: (t) => Math.min(1, 1.001 - Math.pow(2, -10 * t)),
      smoothWheel: true,
    });
    const raf = (time) => {
      lenis.raf(time);
      if (window.ScrollTrigger) window.ScrollTrigger.update();
      window.requestAnimationFrame(raf);
    };
    window.requestAnimationFrame(raf);
  }

  const jumpTo = (selector) => {
    const target = document.querySelector(selector);
    if (!target) return;
    setIslandOpen(false);
    if (lenis) {
      lenis.scrollTo(target, { offset: -72, duration: 1.1 });
    } else {
      target.scrollIntoView({ behavior: reduced ? "auto" : "smooth" });
    }
  };

  document.querySelectorAll("[data-jump]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const sel = btn.getAttribute("data-jump");
      if (sel) jumpTo(sel);
    });
  });

  // --- Hero Dual Stage Tabs (Launch Film vs Live Capture) ---
  const tabFilm = document.getElementById("tab-film");
  const tabLive = document.getElementById("tab-live");
  const panelFilm = document.getElementById("panel-film");
  const panelLive = document.getElementById("panel-live");
  const filmVideo = document.getElementById("muse-film");

  const setHeroTab = (mode) => {
    const isFilm = mode === "film";
    if (tabFilm) {
      tabFilm.classList.toggle("is-active", isFilm);
      tabFilm.setAttribute("aria-selected", String(isFilm));
    }
    if (tabLive) {
      tabLive.classList.toggle("is-active", !isFilm);
      tabLive.setAttribute("aria-selected", String(!isFilm));
    }
    if (panelFilm) panelFilm.hidden = !isFilm;
    if (panelLive) panelLive.hidden = isFilm;
    if (filmVideo && !isFilm && !filmVideo.paused) filmVideo.pause();
  };

  if (tabFilm) tabFilm.addEventListener("click", () => setHeroTab("film"));
  if (tabLive) tabLive.addEventListener("click", () => setHeroTab("live"));

  // --- 28s Launch Film Controls & Viewport-Aware Playback ---
  const filmPlayBtn = document.getElementById("film-play-btn");
  const filmMuteBtn = document.getElementById("film-mute-btn");
  const filmFsBtn = document.getElementById("film-fs-btn");
  const filmTrack = document.getElementById("film-track");
  const filmProgressFill = document.getElementById("film-progress-fill");

  if (filmVideo) {
    const syncFilmUI = () => {
      if (filmPlayBtn) filmPlayBtn.textContent = filmVideo.paused ? "Play" : "Pause";
      if (filmMuteBtn) {
        filmMuteBtn.textContent = filmVideo.muted ? "Sound Off" : "Sound On";
        filmMuteBtn.classList.toggle("is-on", !filmVideo.muted);
      }
    };

    const togglePlay = () => {
      if (filmVideo.paused) filmVideo.play().catch(() => {});
      else filmVideo.pause();
    };

    filmVideo.addEventListener("click", togglePlay);
    filmVideo.addEventListener("play", syncFilmUI);
    filmVideo.addEventListener("pause", syncFilmUI);
    filmVideo.addEventListener("volumechange", syncFilmUI);
    filmVideo.addEventListener("timeupdate", () => {
      if (!filmProgressFill || !filmVideo.duration) return;
      const pct = Math.min(100, Math.max(0, (filmVideo.currentTime / filmVideo.duration) * 100));
      filmProgressFill.style.width = `${pct.toFixed(2)}%`;
    });

    if (filmPlayBtn) filmPlayBtn.addEventListener("click", togglePlay);
    if (filmMuteBtn) {
      filmMuteBtn.addEventListener("click", () => {
        filmVideo.muted = !filmVideo.muted;
        if (!filmVideo.muted && filmVideo.paused) filmVideo.play().catch(() => {});
        syncFilmUI();
      });
    }
    if (filmFsBtn) {
      filmFsBtn.addEventListener("click", () => {
        if (filmVideo.requestFullscreen) filmVideo.requestFullscreen().catch(() => {});
      });
    }
    if (filmTrack) {
      filmTrack.addEventListener("click", (e) => {
        if (!filmVideo.duration) return;
        const rect = filmTrack.getBoundingClientRect();
        const ratio = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
        filmVideo.currentTime = ratio * filmVideo.duration;
      });
    }

    if ("IntersectionObserver" in window && !reduced) {
      const obs = new IntersectionObserver(
        (entries) => {
          entries.forEach((entry) => {
            const filmVisible = panelFilm && !panelFilm.hidden;
            if (filmVisible && entry.isIntersecting && entry.intersectionRatio >= 0.35) {
              filmVideo.play().catch(() => {});
            } else if (!entry.isIntersecting && !filmVideo.paused) {
              filmVideo.pause();
            }
          });
        },
        { threshold: [0, 0.35] },
      );
      obs.observe(filmVideo);
    }

    syncFilmUI();
  }

  // --- Interactive 3-Layer Exploded Stack (Click any layer row to inspect) ---
  const layerRows = Array.from(document.querySelectorAll(".layer-row"));
  const stack = document.getElementById("exploded-stack");
  const expIsland = document.getElementById("exp-island");
  const expUi = document.getElementById("exp-ui");
  const expCore = document.getElementById("exp-core");

  const setActiveLayer = (idx) => {
    layerRows.forEach((btn, i) => {
      const on = i === idx;
      btn.classList.toggle("is-active", on);
      btn.setAttribute("aria-selected", String(on));
    });
    if (!stack || !expIsland || !expUi || !expCore) return;
    if (reduced) return;

    if (idx === 0) {
      stack.style.transform = "rotateX(16deg) rotateY(-14deg) scale(0.96)";
      expIsland.style.transform = "translateX(-50%) translateZ(96px) translateY(-20px)";
      expIsland.style.opacity = "1";
      expUi.style.transform = "translateZ(18px)";
      expUi.style.opacity = "0.78";
      expCore.style.transform = "translateZ(-64px) translateY(28px)";
      expCore.style.opacity = "0.52";
    } else if (idx === 1) {
      stack.style.transform = "rotateX(10deg) rotateY(-8deg) scale(0.98)";
      expIsland.style.transform = "translateX(-50%) translateZ(64px) translateY(-16px)";
      expIsland.style.opacity = "0.55";
      expUi.style.transform = "translateZ(48px)";
      expUi.style.opacity = "1";
      expCore.style.transform = "translateZ(-56px) translateY(24px)";
      expCore.style.opacity = "0.55";
    } else {
      stack.style.transform = "rotateX(22deg) rotateY(12deg) scale(0.95)";
      expIsland.style.transform = "translateX(-50%) translateZ(105px) translateY(-48px)";
      expIsland.style.opacity = "0.35";
      expUi.style.transform = "translateZ(36px) translateY(-26px)";
      expUi.style.opacity = "0.35";
      expCore.style.transform = "translateZ(10px) translateY(20px)";
      expCore.style.opacity = "1";
    }
  };

  layerRows.forEach((btn, idx) => {
    btn.addEventListener("click", () => setActiveLayer(idx));
  });
  setActiveLayer(0);

  // --- Interactive Dynamic Island State Switcher (Clean single-state focus, zero empty void) ---
  const islandNotes = [
    "Hidden sliver: 112x10 px anchored at the top center of your monitor. Stays out of fullscreen apps and wakes after a 3-second hover or click.",
    "Compact pill: solid-black Win32 overlay showing album cover, active title, and a live 5-bar waveform.",
    "Expanded notch: interactive seekbar, playback transport, hover volume, and instant Like synced with SQLite.",
  ];
  const stateBtns = Array.from(document.querySelectorAll(".state-btn"));
  const islandNoteEl = document.getElementById("island-state-note");
  const diViews = [
    document.getElementById("di-view-0"),
    document.getElementById("di-view-1"),
    document.getElementById("di-view-2"),
  ];

  const setIslandDemoState = (idx) => {
    stateBtns.forEach((b, i) => {
      const on = i === idx;
      b.classList.toggle("active", on);
      b.setAttribute("aria-selected", String(on));
    });
    diViews.forEach((view, i) => {
      if (view) view.hidden = i !== idx;
    });
    if (islandNoteEl) islandNoteEl.textContent = islandNotes[idx] || islandNotes[0];
  };

  stateBtns.forEach((btn, idx) => {
    btn.addEventListener("click", () => setIslandDemoState(idx));
  });
  setIslandDemoState(0);

  // --- Live Active Section Tracker for Top Dynamic Island HUD ---
  if (window.gsap && window.ScrollTrigger) {
    window.gsap.registerPlugin(window.ScrollTrigger);
    document.querySelectorAll("[data-chapter-name]").forEach((sec) => {
      const label = sec.getAttribute("data-chapter-name");
      window.ScrollTrigger.create({
        trigger: sec,
        start: "top 45%",
        end: "bottom 45%",
        refreshPriority: -1,
        onEnter: () => {
          if (islandChapterLabel && label) islandChapterLabel.textContent = label;
        },
        onEnterBack: () => {
          if (islandChapterLabel && label) islandChapterLabel.textContent = label;
        },
      });
    });
  }
})();
