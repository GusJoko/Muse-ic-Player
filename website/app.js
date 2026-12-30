(() => {
  const reducedQuery = window.matchMedia("(prefers-reduced-motion: reduce)");
  const prefersReduced = () => reducedQuery.matches;
  const gsap = window.gsap || null;
  const ScrollTrigger = window.ScrollTrigger || null;
  const hasGsap = Boolean(gsap && ScrollTrigger);

  if (hasGsap) {
    gsap.registerPlugin(ScrollTrigger);
    document.documentElement.classList.add("has-gsap");
  }

  // --- Floating Solid-Black Dynamic Island Nav Pill ---
  const liveIsland = document.getElementById("live-island");
  const islandToggle = document.getElementById("live-island-toggle");
  const islandDrawer = document.getElementById("live-island-drawer");
  const islandChapterLabel = document.getElementById("island-chapter-label");
  let currentChapter = islandChapterLabel ? islandChapterLabel.textContent : "Overview";

  const setIslandOpen = (open) => {
    if (!liveIsland || !islandToggle) return;
    const isCurrentlyOpen = liveIsland.classList.contains("is-open");
    if (isCurrentlyOpen === open) return;

    islandToggle.setAttribute("aria-expanded", String(open));

    if (!hasGsap || !islandDrawer) {
      liveIsland.classList.toggle("is-open", open);
      return;
    }

    const jumps = islandDrawer.querySelectorAll(".island-jump");
    gsap.killTweensOf([islandDrawer, jumps]);

    if (open) {
      liveIsland.classList.add("is-open");
      if (prefersReduced()) {
        gsap.fromTo(islandDrawer, { opacity: 0 }, { opacity: 1, duration: 0.16, ease: "power2.out" });
      } else {
        gsap.fromTo(
          islandDrawer,
          { opacity: 0, y: -8, scale: 0.94 },
          { opacity: 1, y: 0, scale: 1, duration: 0.34, ease: "expo.out" },
        );
        gsap.fromTo(
          jumps,
          { opacity: 0, y: 6 },
          { opacity: 1, y: 0, duration: 0.28, stagger: 0.035, ease: "power3.out", overwrite: "auto" },
        );
      }
    } else if (prefersReduced()) {
      gsap.to(islandDrawer, {
        opacity: 0,
        duration: 0.12,
        ease: "power2.in",
        onComplete: () => {
          liveIsland.classList.remove("is-open");
          gsap.set(islandDrawer, { clearProps: "opacity" });
        },
      });
    } else {
      gsap.to(islandDrawer, {
        opacity: 0,
        y: -6,
        scale: 0.96,
        duration: 0.18,
        ease: "power2.in",
        onComplete: () => {
          liveIsland.classList.remove("is-open");
          gsap.set(islandDrawer, { clearProps: "opacity,y,scale" });
        },
      });
    }
  };

  const setChapterLabel = (nextLabel) => {
    if (!islandChapterLabel || !nextLabel || nextLabel === currentChapter) return;
    currentChapter = nextLabel;
    if (!hasGsap) {
      islandChapterLabel.textContent = nextLabel;
      return;
    }
    gsap.killTweensOf(islandChapterLabel);
    if (prefersReduced()) {
      islandChapterLabel.textContent = nextLabel;
      gsap.fromTo(islandChapterLabel, { opacity: 0.35 }, { opacity: 1, duration: 0.18, ease: "power2.out" });
      return;
    }
    gsap.to(islandChapterLabel, {
      opacity: 0,
      y: -5,
      duration: 0.14,
      ease: "power2.in",
      onComplete: () => {
        islandChapterLabel.textContent = nextLabel;
        gsap.fromTo(
          islandChapterLabel,
          { opacity: 0, y: 6 },
          { opacity: 1, y: 0, duration: 0.28, ease: "expo.out" },
        );
      },
    });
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

  // --- Smooth Scroll Navigation (Lenis synced cleanly to GSAP ticker) ---
  let lenis = null;
  if (!prefersReduced() && window.Lenis) {
    lenis = new window.Lenis({
      duration: 1.08,
      easing: (t) => Math.min(1, 1.001 - Math.pow(2, -10 * t)),
      smoothWheel: true,
    });
    if (hasGsap) {
      lenis.on("scroll", ScrollTrigger.update);
      gsap.ticker.add((time) => {
        lenis.raf(time * 1000);
      });
      gsap.ticker.lagSmoothing(0);
    } else {
      const raf = (time) => {
        lenis.raf(time);
        window.requestAnimationFrame(raf);
      };
      window.requestAnimationFrame(raf);
    }
  }

  const jumpTo = (selector) => {
    const target = document.querySelector(selector);
    if (!target) return;
    setIslandOpen(false);
    if (lenis) {
      lenis.scrollTo(target, { offset: -72, duration: 1.1 });
    } else {
      target.scrollIntoView({ behavior: prefersReduced() ? "auto" : "smooth" });
    }
  };

  document.querySelectorAll("[data-jump]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const sel = btn.getAttribute("data-jump");
      if (sel) jumpTo(sel);
    });
  });

  // --- Hero Dual Stage Tabs (Launch Film vs Live Capture + GSAP hotspot reveal) ---
  const tabFilm = document.getElementById("tab-film");
  const tabLive = document.getElementById("tab-live");
  const panelFilm = document.getElementById("panel-film");
  const panelLive = document.getElementById("panel-live");
  const filmVideo = document.getElementById("muse-film");
  const liveHotspots = Array.from(document.querySelectorAll("#panel-live .hotspot"));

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

    const activePanel = isFilm ? panelFilm : panelLive;
    if (hasGsap && activePanel) {
      gsap.killTweensOf([activePanel, ...liveHotspots]);
      if (prefersReduced()) {
        gsap.fromTo(activePanel, { opacity: 0 }, { opacity: 1, duration: 0.18, ease: "power2.out" });
      } else {
        gsap.fromTo(
          activePanel,
          { opacity: 0, y: 12, scale: 0.99 },
          { opacity: 1, y: 0, scale: 1, duration: 0.45, ease: "expo.out", clearProps: "transform" },
        );
        if (!isFilm && liveHotspots.length) {
          gsap.fromTo(
            liveHotspots,
            { opacity: 0, scale: 0.86, y: 8 },
            {
              opacity: 1,
              scale: 1,
              y: 0,
              duration: 0.42,
              stagger: 0.06,
              delay: 0.08,
              ease: "expo.out",
              clearProps: "transform",
            },
          );
        }
      }
    }
  };

  if (tabFilm) tabFilm.addEventListener("click", () => setHeroTab("film"));
  if (tabLive) tabLive.addEventListener("click", () => setHeroTab("live"));

  // --- Launch Film Controls & Viewport-Aware Playback ---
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

    if ("IntersectionObserver" in window && !prefersReduced()) {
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

  // --- Section 2: 3-Layer Exploded Architecture Stack (Scroll-Scrubbed + Interactive Click Focus) ---
  const layerRows = Array.from(document.querySelectorAll(".layer-row"));
  const stack = document.getElementById("exploded-stack");
  const expIsland = document.getElementById("exp-island");
  const expUi = document.getElementById("exp-ui");
  const expCore = document.getElementById("exp-core");

  const layerPoses = [
    {
      stack: { rotationX: 16, rotationY: -14, scale: 0.96 },
      island: { xPercent: -50, z: 96, y: -20, opacity: 1 },
      ui: { z: 18, y: 0, opacity: 0.78 },
      core: { z: -64, y: 28, opacity: 0.52 },
    },
    {
      stack: { rotationX: 10, rotationY: -6, scale: 0.99 },
      island: { xPercent: -50, z: 68, y: -24, opacity: 0.56 },
      ui: { z: 54, y: 0, opacity: 1 },
      core: { z: -56, y: 24, opacity: 0.54 },
    },
    {
      stack: { rotationX: 22, rotationY: 13, scale: 0.95 },
      island: { xPercent: -50, z: 112, y: -52, opacity: 0.34 },
      ui: { z: 40, y: -28, opacity: 0.34 },
      core: { z: 14, y: 20, opacity: 1 },
    },
  ];

  let activeLayerIdx = 0;
  let userLockedLayer = false;

  const setLayerTabUI = (idx) => {
    activeLayerIdx = idx;
    layerRows.forEach((btn, i) => {
      const on = i === idx;
      btn.classList.toggle("is-active", on);
      btn.setAttribute("aria-selected", String(on));
    });
  };

  const applyLayerPose = (idx, animate = true) => {
    setLayerTabUI(idx);
    if (!stack || !expIsland || !expUi || !expCore) return;
    const pose = layerPoses[idx] || layerPoses[0];

    if (prefersReduced()) {
      expIsland.style.opacity = String(pose.island.opacity);
      expUi.style.opacity = String(pose.ui.opacity);
      expCore.style.opacity = String(pose.core.opacity);
      return;
    }

    if (hasGsap) {
      const dur = animate ? 0.68 : 0;
      const ease = "expo.out";
      gsap.to(stack, { ...pose.stack, duration: dur, ease, overwrite: "auto" });
      gsap.to(expIsland, { ...pose.island, duration: dur, ease, overwrite: "auto" });
      gsap.to(expUi, { ...pose.ui, duration: dur, ease, overwrite: "auto" });
      gsap.to(expCore, { ...pose.core, duration: dur, ease, overwrite: "auto" });
    } else {
      stack.style.transform = `rotateX(${pose.stack.rotationX}deg) rotateY(${pose.stack.rotationY}deg) scale(${pose.stack.scale})`;
      expIsland.style.transform = `translateX(-50%) translateZ(${pose.island.z}px) translateY(${pose.island.y}px)`;
      expIsland.style.opacity = String(pose.island.opacity);
      expUi.style.transform = `translateZ(${pose.ui.z}px) translateY(${pose.ui.y}px)`;
      expUi.style.opacity = String(pose.ui.opacity);
      expCore.style.transform = `translateZ(${pose.core.z}px) translateY(${pose.core.y}px)`;
      expCore.style.opacity = String(pose.core.opacity);
    }
  };

  layerRows.forEach((btn, idx) => {
    btn.addEventListener("click", () => {
      userLockedLayer = true;
      applyLayerPose(idx, true);
    });
  });

  applyLayerPose(0, false);

  // --- Section 3: Pure Win32 Dynamic Island State Switcher (GSAP Morph Transition) ---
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
  const diSliver = document.getElementById("di-sliver");

  let activeIslandMode = 0;
  let userLockedIsland = false;

  const setIslandDemoState = (idx, animate = true) => {
    const prevIdx = activeIslandMode;
    activeIslandMode = idx;

    stateBtns.forEach((b, i) => {
      const on = i === idx;
      b.classList.toggle("active", on);
      b.setAttribute("aria-selected", String(on));
    });

    const nextView = diViews[idx];
    const prevView = diViews[prevIdx];
    const nextNote = islandNotes[idx] || islandNotes[0];

    if (!hasGsap || !animate || prevIdx === idx) {
      diViews.forEach((view, i) => {
        if (view) view.hidden = i !== idx;
      });
      if (islandNoteEl) islandNoteEl.textContent = nextNote;
      return;
    }

    const revealNext = () => {
      diViews.forEach((view, i) => {
        if (view) view.hidden = i !== idx;
      });
      if (!nextView) return;
      if (prefersReduced()) {
        gsap.fromTo(nextView, { opacity: 0 }, { opacity: 1, duration: 0.18, ease: "power2.out" });
      } else {
        gsap.fromTo(
          nextView,
          { opacity: 0, y: 14, scale: 0.96 },
          { opacity: 1, y: 0, scale: 1, duration: 0.48, ease: "expo.out", clearProps: "transform" },
        );
        if (idx === 0 && diSliver) {
          gsap.fromTo(
            diSliver,
            { scaleX: 0.55, opacity: 0.6 },
            { scaleX: 1, opacity: 1, duration: 0.46, ease: "expo.out", clearProps: "transform" },
          );
        }
      }
    };

    if (islandNoteEl) {
      gsap.killTweensOf(islandNoteEl);
      gsap.to(islandNoteEl, {
        opacity: 0,
        y: prefersReduced() ? 0 : -4,
        duration: 0.14,
        ease: "power2.in",
        onComplete: () => {
          islandNoteEl.textContent = nextNote;
          gsap.fromTo(
            islandNoteEl,
            { opacity: 0, y: prefersReduced() ? 0 : 6 },
            { opacity: 1, y: 0, duration: 0.3, ease: "expo.out", clearProps: "transform" },
          );
        },
      });
    }

    gsap.killTweensOf(diViews.filter(Boolean));
    if (prevView && !prevView.hidden) {
      gsap.to(prevView, {
        opacity: 0,
        y: prefersReduced() ? 0 : -10,
        scale: prefersReduced() ? 1 : 0.97,
        duration: 0.18,
        ease: "power2.in",
        onComplete: () => {
          gsap.set(prevView, { clearProps: "opacity,y,scale" });
          revealNext();
        },
      });
    } else {
      revealNext();
    }
  };

  stateBtns.forEach((btn, idx) => {
    btn.addEventListener("click", () => {
      userLockedIsland = true;
      setIslandDemoState(idx, true);
    });
  });

  setIslandDemoState(0, false);

  // --- GSAP + ScrollTrigger Choreography ---
  if (hasGsap) {
    const mm = gsap.matchMedia();

    // 1. Always-on Chapter HUD Tracker (runs in both full & reduced motion)
    document.querySelectorAll("[data-chapter-name]").forEach((sec) => {
      const label = sec.getAttribute("data-chapter-name");
      ScrollTrigger.create({
        trigger: sec,
        start: "top 45%",
        end: "bottom 45%",
        refreshPriority: -1,
        onEnter: () => setChapterLabel(label),
        onEnterBack: () => setChapterLabel(label),
      });
    });

    // 2. Full Motion Choreography (strictly gated away from prefers-reduced-motion)
    mm.add("(prefers-reduced-motion: no-preference)", () => {
      // A. Rehearsed Above-the-Fold Hero Arrival (from visible DOM defaults)
      const heroTl = gsap.timeline({ defaults: { ease: "expo.out" } });
      heroTl
        .from(".hero-copy h1", {
          y: 28,
          opacity: 0,
          duration: 0.78,
          clearProps: "transform,opacity",
        })
        .from(
          ".hero-copy .lead, .hero-actions, .hero-meta",
          {
            y: 18,
            opacity: 0,
            duration: 0.62,
            stagger: 0.08,
            clearProps: "transform,opacity",
          },
          "-=0.48",
        )
        .from(
          ".stage-switcher-wrap",
          {
            y: 14,
            opacity: 0,
            duration: 0.5,
            clearProps: "transform,opacity",
          },
          "-=0.42",
        )
        .from(
          ".hero-stage-shell",
          {
            y: 24,
            scale: 0.97,
            opacity: 0,
            duration: 0.78,
            clearProps: "transform,opacity",
          },
          "-=0.45",
        );

      // Subtle scrubbed depth settle as Hero scrolls away
      gsap.to(".hero-stage-shell", {
        y: -26,
        scale: 0.985,
        ease: "none",
        scrollTrigger: {
          trigger: ".hero",
          start: "top top",
          end: "bottom top",
          scrub: 0.8,
        },
      });

      // B. Focal Moment — Scroll-Driven 3-Layer Architectural Dissection (#teardown)
      const teardownEl = document.getElementById("teardown");
      if (teardownEl && stack && expIsland && expUi && expCore) {
        gsap.from("#teardown .split-copy > h2, #teardown .split-copy > .body-copy", {
          y: 22,
          opacity: 0,
          duration: 0.65,
          stagger: 0.08,
          ease: "expo.out",
          clearProps: "transform,opacity",
          scrollTrigger: {
            trigger: teardownEl,
            start: "top 78%",
            once: true,
          },
        });

        gsap.from("#teardown .layer-row", {
          x: -14,
          opacity: 0,
          duration: 0.52,
          stagger: 0.07,
          ease: "expo.out",
          clearProps: "transform,opacity",
          scrollTrigger: {
            trigger: "#teardown .layer-list",
            start: "top 82%",
            once: true,
          },
        });

        // Scrubbed 3D depth progression across the section (yields immediately if user clicks a layer)
        ScrollTrigger.create({
          trigger: teardownEl,
          start: "top 68%",
          end: "bottom 38%",
          scrub: 0.65,
          onUpdate: (self) => {
            if (userLockedLayer) return;
            const p = self.progress;
            const stageIdx = p < 0.34 ? 0 : p < 0.68 ? 1 : 2;
            if (stageIdx !== activeLayerIdx) setLayerTabUI(stageIdx);

            // Smoothly interpolate 3D dissection pose from progress 0 -> 1
            const rotX = 16 - p * 6 + (p > 0.5 ? (p - 0.5) * 24 : 0);
            const rotY = -14 + p * 27;
            const sc = 0.96 + Math.sin(p * Math.PI) * 0.035;
            gsap.set(stack, { rotationX: rotX, rotationY: rotY, scale: sc });
            gsap.set(expIsland, {
              xPercent: -50,
              z: 96 + p * 16,
              y: -20 - p * 30,
              opacity: stageIdx === 0 ? 1 : stageIdx === 1 ? 0.58 : 0.36,
            });
            gsap.set(expUi, {
              z: 18 + Math.sin(p * Math.PI) * 38,
              y: p > 0.5 ? -(p - 0.5) * 52 : 0,
              opacity: stageIdx === 1 ? 1 : stageIdx === 0 ? 0.78 : 0.36,
            });
            gsap.set(expCore, {
              z: -64 + p * 78,
              y: 28 - p * 8,
              opacity: stageIdx === 2 ? 1 : 0.54,
            });
          },
          onLeaveBack: () => {
            userLockedLayer = false;
            applyLayerPose(0, true);
          },
        });
      }

      // C. Dynamic Island Section — Entrance + Scroll-Assisted State Preview
      const islandDeepEl = document.getElementById("island-deep");
      if (islandDeepEl) {
        gsap.from("#island-deep .split-copy > *, #island-showcase", {
          y: 22,
          opacity: 0,
          duration: 0.62,
          stagger: 0.07,
          ease: "expo.out",
          clearProps: "transform,opacity",
          scrollTrigger: {
            trigger: islandDeepEl,
            start: "top 78%",
            once: true,
          },
        });

        ScrollTrigger.create({
          trigger: islandDeepEl,
          start: "top 62%",
          end: "bottom 35%",
          onUpdate: (self) => {
            if (userLockedIsland) return;
            const targetMode = self.progress < 0.34 ? 0 : self.progress < 0.68 ? 1 : 2;
            if (targetMode !== activeIslandMode) {
              setIslandDemoState(targetMode, true);
            }
          },
          onLeaveBack: () => {
            userLockedIsland = false;
          },
        });
      }

      // D. Interface Gallery — Clipped Plate Reveal (img + figcaption) + Clean Desktop Column Depth
      const galleryEl = document.getElementById("gallery");
      if (galleryEl) {
        gsap.from("#gallery .section-head > *", {
          y: 20,
          opacity: 0,
          duration: 0.6,
          stagger: 0.08,
          ease: "expo.out",
          clearProps: "transform,opacity",
          scrollTrigger: {
            trigger: galleryEl,
            start: "top 80%",
            once: true,
          },
        });

        document.querySelectorAll("#gallery .plate").forEach((plate, i) => {
          const img = plate.querySelector("img");
          const caption = plate.querySelector("figcaption");
          const delay = (i % 2) * 0.08;

          if (img) {
            gsap.fromTo(
              img,
              { opacity: 0, clipPath: "inset(0% 0% 10% 0% round 16px)" },
              {
                opacity: 1,
                clipPath: "inset(0% 0% 0% 0% round 16px)",
                duration: 0.78,
                delay,
                ease: "expo.out",
                clearProps: "opacity,clipPath",
                scrollTrigger: {
                  trigger: plate,
                  start: "top 84%",
                  once: true,
                },
              },
            );
          }

          if (caption) {
            gsap.from(caption, {
              y: 16,
              opacity: 0,
              duration: 0.6,
              delay: delay + 0.08,
              ease: "expo.out",
              clearProps: "transform,opacity",
              scrollTrigger: {
                trigger: plate,
                start: "top 84%",
                once: true,
              },
            });
          }
        });
      }

      // E. Engineering Spec Ledger — Crisp Hairline Row Stagger (capped total delay)
      const archEl = document.getElementById("architecture");
      if (archEl) {
        gsap.from("#architecture .section-head > *", {
          y: 20,
          opacity: 0,
          duration: 0.6,
          stagger: 0.08,
          ease: "expo.out",
          clearProps: "transform,opacity",
          scrollTrigger: {
            trigger: archEl,
            start: "top 80%",
            once: true,
          },
        });

        gsap.from("#architecture .spec-row", {
          y: 18,
          opacity: 0,
          duration: 0.54,
          stagger: 0.055,
          ease: "expo.out",
          clearProps: "transform,opacity",
          scrollTrigger: {
            trigger: "#architecture .spec-ledger",
            start: "top 82%",
            once: true,
          },
        });
      }

      // F. Closing Download Band — Confident Arrival
      const closingEl = document.getElementById("download");
      if (closingEl) {
        gsap.from("#download .closing-copy > *, #download .closing-actions", {
          y: 20,
          opacity: 0,
          duration: 0.64,
          stagger: 0.08,
          ease: "expo.out",
          clearProps: "transform,opacity",
          scrollTrigger: {
            trigger: closingEl,
            start: "top 84%",
            once: true,
          },
        });
      }
    });

    // 3. Desktop-Only Editorial Column Depth Scrub (reverts cleanly below 901px)
    mm.add("(min-width: 901px) and (prefers-reduced-motion: no-preference)", () => {
      document.querySelectorAll("#gallery .plate").forEach((plate, i) => {
        const shift = i % 2 === 0 ? -14 : 16;
        gsap.fromTo(
          plate,
          { y: -shift * 0.5 },
          {
            y: shift,
            ease: "none",
            scrollTrigger: {
              trigger: plate,
              start: "top bottom",
              end: "bottom top",
              scrub: 0.9,
            },
          },
        );
      });
    });

    // Ensure ScrollTrigger recalculates once web fonts & images settle
    window.addEventListener("load", () => {
      ScrollTrigger.refresh();
    });
  }
})();
