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

  // --- Utility: Screen-Reader-Safe Split-Word Kinetic Masking ---
  const splitHeadingWords = (el) => {
    if (!el || el.dataset.splitDone === "true") {
      return el ? Array.from(el.querySelectorAll(".word-inner")) : [];
    }
    const raw = (el.textContent || "").trim();
    if (!raw) return [];
    el.setAttribute("aria-label", raw);
    el.dataset.splitDone = "true";
    const words = raw.split(/\s+/);
    el.textContent = "";
    const inners = [];
    words.forEach((word, i) => {
      const mask = document.createElement("span");
      mask.className = "word-mask";
      mask.setAttribute("aria-hidden", "true");
      const inner = document.createElement("span");
      inner.className = "word-inner";
      inner.textContent = word;
      mask.appendChild(inner);
      el.appendChild(mask);
      if (i < words.length - 1) el.appendChild(document.createTextNode(" "));
      inners.push(inner);
    });
    return inners;
  };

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
          { opacity: 0, y: -10, scale: 0.92 },
          { opacity: 1, y: 0, scale: 1, duration: 0.36, ease: "expo.out" },
        );
        gsap.fromTo(
          jumps,
          { opacity: 0, y: 8 },
          { opacity: 1, y: 0, duration: 0.3, stagger: 0.04, ease: "power3.out", overwrite: "auto" },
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
        y: -8,
        scale: 0.94,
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
      y: -6,
      duration: 0.14,
      ease: "power2.in",
      onComplete: () => {
        islandChapterLabel.textContent = nextLabel;
        gsap.fromTo(
          islandChapterLabel,
          { opacity: 0, y: 7 },
          { opacity: 1, y: 0, duration: 0.32, ease: "expo.out" },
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

  // --- Smooth Scroll Navigation (Lenis synced directly to GSAP ticker) ---
  let lenis = null;
  if (!prefersReduced() && window.Lenis) {
    lenis = new window.Lenis({
      duration: 1.12,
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

  const scrollToY = (y) => {
    if (lenis) {
      lenis.scrollTo(y, { duration: 1.0 });
    } else {
      window.scrollTo({ top: y, behavior: prefersReduced() ? "auto" : "smooth" });
    }
  };

  const jumpTo = (selector) => {
    const target = document.querySelector(selector);
    if (!target) return;
    setIslandOpen(false);
    if (selector === "#teardown" && teardownPinTrigger) {
      scrollToY(teardownPinTrigger.start + 12);
      return;
    }
    if (selector === "#island-deep" && islandPinTrigger) {
      scrollToY(islandPinTrigger.start + 12);
      return;
    }
    if (lenis) {
      lenis.scrollTo(target, { offset: -72, duration: 1.15 });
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

  // --- Hero Dual Stage Tabs (Launch Film vs Live Capture + Bold Hotspot Pop-In) ---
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
          { opacity: 0, y: 20, scale: 0.97 },
          { opacity: 1, y: 0, scale: 1, duration: 0.55, ease: "expo.out", clearProps: "transform" },
        );
        if (!isFilm && liveHotspots.length) {
          gsap.fromTo(
            liveHotspots,
            { opacity: 0, scale: 0.72, y: 14 },
            {
              opacity: 1,
              scale: 1,
              y: 0,
              duration: 0.52,
              stagger: 0.075,
              delay: 0.1,
              ease: "back.out(1.6)",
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

  // --- Section 2: 3-Layer Exploded Architecture Stack ---
  const layerRows = Array.from(document.querySelectorAll(".layer-row"));
  const stack = document.getElementById("exploded-stack");
  const expIsland = document.getElementById("exp-island");
  const expUi = document.getElementById("exp-ui");
  const expCore = document.getElementById("exp-core");
  const teardownProgressFill = document.getElementById("teardown-progress-fill");

  const layerPoses = [
    {
      stack: { rotationX: 20, rotationY: -18, scale: 0.96 },
      island: { xPercent: -50, z: 126, y: -38, scale: 1.07, opacity: 1 },
      ui: { z: 10, y: 8, scale: 0.97, opacity: 0.64 },
      core: { z: -88, y: 42, scale: 0.94, opacity: 0.42 },
    },
    {
      stack: { rotationX: 8, rotationY: -6, scale: 1.02 },
      island: { xPercent: -50, z: 76, y: -64, scale: 0.96, opacity: 0.44 },
      ui: { z: 74, y: 0, scale: 1.02, opacity: 1 },
      core: { z: -72, y: 34, scale: 0.95, opacity: 0.45 },
    },
    {
      stack: { rotationX: 24, rotationY: 16, scale: 0.96 },
      island: { xPercent: -50, z: 130, y: -88, scale: 0.92, opacity: 0.22 },
      ui: { z: 54, y: -56, scale: 0.94, opacity: 0.24 },
      core: { z: 34, y: 18, scale: 1.04, opacity: 1 },
    },
  ];

  let activeLayerIdx = 0;
  let teardownPinTrigger = null;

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
    if (window.__museSculta?.setTeardownLayer) {
      window.__museSculta.setTeardownLayer(idx);
    }
    if (!stack || !expIsland || !expUi || !expCore) return;
    const pose = layerPoses[idx] || layerPoses[0];

    if (prefersReduced()) {
      expIsland.style.opacity = String(pose.island.opacity);
      expUi.style.opacity = String(pose.ui.opacity);
      expCore.style.opacity = String(pose.core.opacity);
      return;
    }

    if (hasGsap) {
      const dur = animate ? 0.72 : 0;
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
      if (teardownPinTrigger) {
        const targets = [0.16, 0.52, 0.88];
        const y = teardownPinTrigger.start + (teardownPinTrigger.end - teardownPinTrigger.start) * targets[idx];
        scrollToY(y);
      } else {
        applyLayerPose(idx, true);
      }
    });
  });

  applyLayerPose(0, false);

  // --- Section 3: Pure Win32 Dynamic Island State Morph ---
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
  const islandProgressFill = document.getElementById("island-progress-fill");

  let activeIslandMode = 0;
  let islandPinTrigger = null;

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
          { opacity: 0, y: 26, scale: 0.9, clipPath: "inset(10% 4% 10% 4% round 22px)" },
          {
            opacity: 1,
            y: 0,
            scale: 1,
            clipPath: "inset(0% 0% 0% 0% round 22px)",
            duration: 0.56,
            ease: "expo.out",
            clearProps: "transform,clipPath",
          },
        );
        if (idx === 0 && diSliver) {
          gsap.fromTo(
            diSliver,
            { scaleX: 0.35, opacity: 0.5 },
            { scaleX: 1, opacity: 1, duration: 0.52, ease: "expo.out", clearProps: "transform" },
          );
        }
      }
    };

    if (islandNoteEl) {
      gsap.killTweensOf(islandNoteEl);
      gsap.to(islandNoteEl, {
        opacity: 0,
        y: prefersReduced() ? 0 : -6,
        duration: 0.15,
        ease: "power2.in",
        onComplete: () => {
          islandNoteEl.textContent = nextNote;
          gsap.fromTo(
            islandNoteEl,
            { opacity: 0, y: prefersReduced() ? 0 : 10 },
            { opacity: 1, y: 0, duration: 0.36, ease: "expo.out", clearProps: "transform" },
          );
        },
      });
    }

    gsap.killTweensOf(diViews.filter(Boolean));
    if (prevView && !prevView.hidden) {
      gsap.to(prevView, {
        opacity: 0,
        y: prefersReduced() ? 0 : -18,
        scale: prefersReduced() ? 1 : 0.93,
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
      if (islandPinTrigger) {
        const targets = [0.14, 0.5, 0.86];
        const y = islandPinTrigger.start + (islandPinTrigger.end - islandPinTrigger.start) * targets[idx];
        scrollToY(y);
      } else {
        setIslandDemoState(idx, true);
      }
    });
  });

  setIslandDemoState(0, false);

  // --- GSAP 3.12 + ScrollTrigger Full Reveal & Scroll Choreography ---
  if (hasGsap) {
    const mm = gsap.matchMedia();

    // 1. Full-Motion Choreography (Desktop + Mobile, gated away from prefers-reduced-motion)
    mm.add("(prefers-reduced-motion: no-preference)", () => {
      // Top global scroll progress hairline
      const pageProgress = document.getElementById("page-scroll-progress");
      if (pageProgress) {
        gsap.to(pageProgress, {
          scaleX: 1,
          ease: "none",
          scrollTrigger: {
            trigger: document.documentElement,
            start: "top top",
            end: "bottom bottom",
            scrub: 0.25,
          },
        });
      }

      // A. Bold Hero Masked-Word Kinetic Entrance + Cinema Stage Unfold
      const heroH1 = document.querySelector(".hero-copy h1");
      const heroWords = splitHeadingWords(heroH1);
      const heroTl = gsap.timeline({ defaults: { ease: "expo.out" } });

      if (heroWords.length) {
        heroTl.from(heroWords, {
          yPercent: 120,
          rotate: 3,
          opacity: 0,
          duration: 0.95,
          stagger: 0.055,
          clearProps: "transform,opacity",
        });
      }

      heroTl
        .from(
          ".hero-copy .lead, .hero-actions .btn, .hero-meta",
          {
            y: 28,
            opacity: 0,
            duration: 0.72,
            stagger: 0.075,
            clearProps: "transform,opacity",
          },
          "-=0.55",
        )
        .from(
          ".stage-switcher-wrap",
          {
            y: 20,
            scale: 0.94,
            opacity: 0,
            duration: 0.6,
            clearProps: "transform,opacity",
          },
          "-=0.45",
        )
        .from(
          ".hero-stage-shell",
          {
            y: 54,
            scale: 0.91,
            opacity: 0,
            clipPath: "inset(8% 3% 0% 3% round 22px)",
            duration: 1.05,
            clearProps: "transform,opacity,clipPath",
          },
          "-=0.5",
        );

      // Scrubbed Hero Departure (copy lifts softly, stage settles in 3D perspective, 3D squircle pitches)
      gsap.to(".hero-copy", {
        y: -52,
        opacity: 0.2,
        ease: "none",
        scrollTrigger: {
          trigger: ".hero",
          start: "top top",
          end: "bottom 25%",
          scrub: 0.6,
          onUpdate: (self) => {
            window.__museSculta?.setHeroScroll?.(self.progress);
          },
        },
      });

      gsap.to(".hero-stage-shell > .stage-panel", {
        rotationX: 6,
        scale: 0.94,
        y: -24,
        ease: "none",
        scrollTrigger: {
          trigger: ".hero",
          start: "top top",
          end: "bottom top",
          scrub: 0.7,
        },
      });

      // B. Masked Kinetic Word Reveals on Every Section Heading (h2)
      document.querySelectorAll("section h2").forEach((heading) => {
        const words = splitHeadingWords(heading);
        if (!words.length) return;
        gsap.from(words, {
          yPercent: 118,
          rotate: 2.5,
          opacity: 0,
          duration: 0.88,
          stagger: 0.05,
          ease: "expo.out",
          clearProps: "transform,opacity",
          scrollTrigger: {
            trigger: heading,
            start: "top 88%",
            once: true,
          },
        });
      });

      // Reveal body paragraphs & control bars cleanly right behind their heading
      document.querySelectorAll(".section .body-copy, .section .layer-list, .section .island-controls").forEach((el) => {
        gsap.from(el, {
          y: 28,
          opacity: 0,
          duration: 0.75,
          ease: "expo.out",
          clearProps: "transform,opacity",
          scrollTrigger: {
            trigger: el,
            start: "top 88%",
            once: true,
          },
        });
      });

      // C. Interface Gallery — Scrubbed 3D Perspective Unfold + Curtain Clip Reveal
      document.querySelectorAll("#gallery .plate").forEach((plate, i) => {
        const img = plate.querySelector("img");
        const caption = plate.querySelector("figcaption");

        // Unmistakable scrubbed 3D lift as each plate rolls into viewport
        gsap.fromTo(
          plate,
          { y: 84, rotationX: 11, scale: 0.92, opacity: 0.2 },
          {
            y: 0,
            rotationX: 0,
            scale: 1,
            opacity: 1,
            ease: "none",
            scrollTrigger: {
              trigger: plate,
              start: "top 98%",
              end: "top 52%",
              scrub: 0.65,
            },
          },
        );

        if (img) {
          gsap.fromTo(
            img,
            { clipPath: "inset(14% 0% 0% 0% round 16px)" },
            {
              clipPath: "inset(0% 0% 0% 0% round 16px)",
              duration: 0.9,
              delay: (i % 2) * 0.09,
              ease: "expo.out",
              clearProps: "clipPath",
              scrollTrigger: {
                trigger: plate,
                start: "top 86%",
                once: true,
              },
            },
          );
        }

        if (caption) {
          gsap.from(caption, {
            y: 22,
            opacity: 0,
            duration: 0.68,
            delay: 0.08 + (i % 2) * 0.08,
            ease: "expo.out",
            clearProps: "transform,opacity",
            scrollTrigger: {
              trigger: plate,
              start: "top 85%",
              once: true,
            },
          });
        }
      });

      // D. Engineering Spec Ledger — Distinct Staggered Sweep
      const specRows = document.querySelectorAll("#architecture .spec-row");
      if (specRows.length) {
        gsap.from(specRows, {
          y: 38,
          opacity: 0,
          duration: 0.72,
          stagger: 0.08,
          ease: "expo.out",
          clearProps: "transform,opacity",
          scrollTrigger: {
            trigger: "#architecture .spec-ledger",
            start: "top 84%",
            once: true,
          },
        });
      }

      // E. Closing Download Band — Scrubbed Rise + CTA Stagger
      const closingEl = document.getElementById("download");
      if (closingEl) {
        gsap.fromTo(
          "#download .closing-inner",
          { y: 56, scale: 0.96, opacity: 0.3 },
          {
            y: 0,
            scale: 1,
            opacity: 1,
            ease: "none",
            scrollTrigger: {
              trigger: closingEl,
              start: "top 96%",
              end: "top 58%",
              scrub: 0.6,
            },
          },
        );

        gsap.from("#download .closing-actions .btn", {
          y: 24,
          scale: 0.94,
          opacity: 0,
          duration: 0.68,
          stagger: 0.1,
          ease: "expo.out",
          clearProps: "transform,opacity",
          scrollTrigger: {
            trigger: closingEl,
            start: "top 80%",
            once: true,
          },
        });
      }
    });

    // 2. Desktop-Only PINNED Scroll-Choreographed Showpieces (>= 901px)
    mm.add("(min-width: 901px) and (prefers-reduced-motion: no-preference)", () => {
      // Pin 1: 3-Layer Architectural Dissection (#teardown)
      const teardownEl = document.getElementById("teardown");
      if (teardownEl && stack && expIsland && expUi && expCore) {
        const teardownTl = gsap.timeline({
          defaults: { ease: "power1.inOut", duration: 1 },
          scrollTrigger: {
            trigger: teardownEl,
            start: "top 68px",
            end: "+=1350",
            pin: true,
            scrub: 0.75,
            anticipatePin: 1,
            onUpdate: (self) => {
              const p = self.progress;
              if (teardownProgressFill) {
                gsap.set(teardownProgressFill, { scaleX: p });
              }
              window.__museSculta?.setTeardownProgress?.(p);
              const idx = p < 0.34 ? 0 : p < 0.68 ? 1 : 2;
              if (idx !== activeLayerIdx) setLayerTabUI(idx);
            },
          },
        });

        teardownPinTrigger = teardownTl.scrollTrigger;

        // Beat 0 -> 1: Flat start -> Dramatic Win32 Notch separation
        teardownTl
          .fromTo(
            stack,
            { rotationX: 4, rotationY: -4, scale: 0.92 },
            { ...layerPoses[0].stack, duration: 0.35 },
            0,
          )
          .fromTo(
            expIsland,
            { xPercent: -50, z: 20, y: 0, scale: 0.95, opacity: 0.9 },
            { ...layerPoses[0].island, duration: 0.35 },
            0,
          )
          .fromTo(expUi, { z: 0, y: 0, scale: 1, opacity: 1 }, { ...layerPoses[0].ui, duration: 0.35 }, 0)
          .fromTo(expCore, { z: -20, y: 0, scale: 0.96, opacity: 0.35 }, { ...layerPoses[0].core, duration: 0.35 }, 0)

          // Beat 1 -> 2: Svelte 5 UI surges into foreground
          .to(stack, { ...layerPoses[1].stack, duration: 0.9 }, 0.4)
          .to(expIsland, { ...layerPoses[1].island, duration: 0.9 }, 0.4)
          .to(expUi, { ...layerPoses[1].ui, duration: 0.9 }, 0.4)
          .to(expCore, { ...layerPoses[1].core, duration: 0.9 }, 0.4)

          // Beat 2 -> 3: UI & Notch peel away to reveal Rust Audio & SQLite Core
          .to(stack, { ...layerPoses[2].stack, duration: 0.9 }, 1.4)
          .to(expIsland, { ...layerPoses[2].island, duration: 0.9 }, 1.4)
          .to(expUi, { ...layerPoses[2].ui, duration: 0.9 }, 1.4)
          .to(expCore, { ...layerPoses[2].core, duration: 0.9 }, 1.4);
      }

      // Pin 2: Pure Win32 Dynamic Island 3-State Scroll Evolution (#island-deep)
      const islandDeepEl = document.getElementById("island-deep");
      if (islandDeepEl) {
        islandPinTrigger = ScrollTrigger.create({
          trigger: islandDeepEl,
          start: "top 68px",
          end: "+=1050",
          pin: true,
          scrub: 0.5,
          anticipatePin: 1,
          onUpdate: (self) => {
            const p = self.progress;
            if (islandProgressFill) {
              gsap.set(islandProgressFill, { scaleX: p });
            }
            const nextMode = p < 0.34 ? 0 : p < 0.68 ? 1 : 2;
            if (nextMode !== activeIslandMode) {
              setIslandDemoState(nextMode, true);
            }
          },
        });
      }

      return () => {
        teardownPinTrigger = null;
        islandPinTrigger = null;
      };
    });

    // 3. Always-On Chapter HUD Tracker (registered with refreshPriority: -1 so pin spacers compute first)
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

    window.addEventListener("load", () => {
      ScrollTrigger.refresh();
    });
  }
})();
