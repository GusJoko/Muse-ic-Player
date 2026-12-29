(() => {
  document.documentElement.classList.add("js");
  const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  const isDesktop = () => window.matchMedia("(min-width: 961px)").matches;

  // --- Interactive Floating Dynamic Island HUD (click to open jump drawer, hover/scroll updates label) ---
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
      const next = !liveIsland?.classList.contains("is-open");
      setIslandOpen(next);
    });
  }

  document.addEventListener("pointerdown", (e) => {
    if (liveIsland && liveIsland.classList.contains("is-open") && !liveIsland.contains(e.target)) {
      setIslandOpen(false);
    }
  });

  // --- Smooth Jump Handler (works on Hero 3D Hotspots AND Dynamic Island buttons!) ---
  let lenis = null;
  const jumpTo = (selector) => {
    const target = document.querySelector(selector);
    if (!target) return;
    setIslandOpen(false);
    if (lenis) {
      lenis.scrollTo(target, { offset: -24, duration: 1.4 });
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

  // --- Interactive Dynamic Island Mode Switcher (Act 3) ---
  const islandNotes = [
    "Hidden sliver: 112x10 px at the top center, hides automatically in fullscreen apps, and wakes after a 3-second hover or click.",
    "Compact pill: solid-black Win32 notch showing album cover, active title, and a live 5-bar waveform.",
    "Expanded notch: interactive seekbar, shuffle, repeat, hover volume, and instant Like synced with SQLite.",
  ];
  const stateBtns = Array.from(document.querySelectorAll(".state-btn"));
  const islandNoteEl = document.getElementById("island-state-note");
  const diSliver = document.getElementById("di-sliver");
  const diSliverStage = document.getElementById("di-sliver-stage");
  const diPill = document.getElementById("di-pill");
  const diExpanded = document.getElementById("di-expanded");

  const setIslandDemoState = (idx, animate = false) => {
    stateBtns.forEach((b, i) => {
      const on = i === idx;
      b.classList.toggle("active", on);
      b.setAttribute("aria-selected", String(on));
    });
    if (islandNoteEl) islandNoteEl.textContent = islandNotes[idx] || islandNotes[0];

    if (animate && window.gsap && !reduced) {
      window.gsap.to(diSliverStage, { opacity: idx === 0 ? 1 : 0.65, scale: idx === 0 ? 1.03 : 0.96, duration: 0.4 });
      window.gsap.to(diSliver, { scaleX: idx === 0 ? 1.18 : 0.92, duration: 0.4 });
      window.gsap.to(diPill, {
        scale: idx === 1 ? 1.06 : 0.94,
        opacity: idx >= 1 ? 1 : 0.35,
        y: idx === 1 ? -6 : 0,
        duration: 0.45,
        ease: "power3.out",
      });
      window.gsap.to(diExpanded, {
        scale: idx === 2 ? 1.04 : 0.9,
        opacity: idx === 2 ? 1 : 0.3,
        y: idx === 2 ? 0 : 18,
        duration: 0.5,
        ease: "power3.out",
      });
    }
  };

  stateBtns.forEach((btn, idx) => {
    btn.addEventListener("click", () => setIslandDemoState(idx, true));
  });

  // --- Anti-Mainstream Kinetic Typography: Char-Split + Scramble Decoder ---
  const heroKinetic = document.getElementById("hero-kinetic");
  if (heroKinetic && !reduced) {
    const raw = heroKinetic.textContent.trim();
    heroKinetic.textContent = "";
    raw.split("").forEach((ch) => {
      const span = document.createElement("span");
      span.className = "k-char";
      span.textContent = ch === " " ? "\u00A0" : ch;
      heroKinetic.appendChild(span);
    });
  }

  const GLYPHS = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789/+#*";
  const scrambleReveal = (el) => {
    if (!el || reduced || el.dataset.scrambledDone === "1") return;
    el.dataset.scrambledDone = "1";
    const target = el.getAttribute("data-scramble") || el.textContent;
    let frame = 0;
    const total = Math.max(18, Math.min(34, target.length));
    const tick = () => {
      frame += 1;
      const locked = Math.floor((frame / total) * target.length);
      let out = "";
      for (let i = 0; i < target.length; i += 1) {
        const c = target[i];
        if (i < locked || c === " " || c === "." || c === ",") {
          out += c;
        } else {
          out += GLYPHS[(i + frame * 3) % GLYPHS.length];
        }
      }
      el.textContent = out;
      if (frame < total) {
        window.requestAnimationFrame(tick);
      } else {
        el.textContent = target;
      }
    };
    window.requestAnimationFrame(tick);
  };

  // --- Spotlight + 3D Interactive Pointer Tilt ---
  if (!reduced) {
    document.querySelectorAll(".spotlight").forEach((el) => {
      el.addEventListener("pointermove", (e) => {
        const rect = el.getBoundingClientRect();
        el.style.setProperty("--mx", `${e.clientX - rect.left}px`);
        el.style.setProperty("--my", `${e.clientY - rect.top}px`);
      });
    });

    document.querySelectorAll(".tilt-3d").forEach((card) => {
      card.addEventListener("pointermove", (e) => {
        if (!window.gsap) return;
        const rect = card.getBoundingClientRect();
        const rx = ((e.clientY - rect.top) / rect.height - 0.5) * -14;
        const ry = ((e.clientX - rect.left) / rect.width - 0.5) * 16;
        window.gsap.to(card, {
          rotateX: rx,
          rotateY: ry,
          duration: 0.24,
          ease: "power2.out",
          transformPerspective: 900,
        });
      });
      card.addEventListener("pointerleave", () => {
        if (!window.gsap) return;
        window.gsap.to(card, { rotateX: 0, rotateY: 0, duration: 0.55, ease: "elastic.out(1, 0.45)" });
      });
    });

    // Interactive 3D tilt on Hero Muse Stage
    const heroStage = document.getElementById("hero-stage-3d");
    if (heroStage) {
      heroStage.addEventListener("pointermove", (e) => {
        if (!window.gsap) return;
        const rect = heroStage.getBoundingClientRect();
        const rx = ((e.clientY - rect.top) / rect.height - 0.5) * -7;
        const ry = ((e.clientX - rect.left) / rect.width - 0.5) * 9;
        window.gsap.to(heroStage, { rotateX: rx, rotateY: ry, duration: 0.3, ease: "power2.out" });
      });
      heroStage.addEventListener("pointerleave", () => {
        if (!window.gsap) return;
        window.gsap.to(heroStage, { rotateX: 0, rotateY: 0, duration: 0.6, ease: "power3.out" });
      });
    }
  }

  // --- Full-Viewport Interactive 3D WebGL World (Igloo + Lusion + Active Theory Energy) ---
  const canvas = document.getElementById("scene-3d");
  let scrollProgress = 0;
  let scrollVelocity = 0;
  let pointerX = 0;
  let pointerY = 0;
  let rafId = 0;

  if (canvas && window.THREE) {
    try {
      const THREE = window.THREE;
      const renderer = new THREE.WebGLRenderer({
        canvas,
        alpha: true,
        antialias: true,
        powerPreference: "high-performance",
      });
      renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
      renderer.setSize(window.innerWidth, window.innerHeight, false);

      const scene = new THREE.Scene();
      scene.fog = new THREE.FogExp2(0x040c16, 0.055);
      const camera = new THREE.PerspectiveCamera(46, window.innerWidth / window.innerHeight, 0.1, 120);
      camera.position.set(0, 0.2, 12.6);

      scene.add(new THREE.AmbientLight(0x8ed0ff, 0.65));
      const keyLight = new THREE.DirectionalLight(0xf2f8ff, 2.2);
      keyLight.position.set(6, 8, 9);
      scene.add(keyLight);

      const tealLight = new THREE.PointLight(0x28c4e0, 3.4, 36);
      tealLight.position.set(-7, -3, 4);
      scene.add(tealLight);

      const skyLight = new THREE.PointLight(0x8ed0ff, 2.8, 30);
      skyLight.position.set(4, 6, 3);
      scene.add(skyLight);

      const coreGroup = new THREE.Group();
      scene.add(coreGroup);

      // Refined Liquid-Glass Acoustic Core (deep atmospheric sculpture, never crowds copy)
      const knot = new THREE.Mesh(
        new THREE.TorusKnotGeometry(1.45, 0.14, 180, 32, 2, 3),
        new THREE.MeshPhysicalMaterial({
          color: 0x3ba2de,
          emissive: 0x0a2e4f,
          roughness: 0.14,
          metalness: 0.45,
          clearcoat: 1.0,
          clearcoatRoughness: 0.06,
          transparent: true,
          opacity: 0.56,
        }),
      );
      coreGroup.add(knot);

      // 3 Gyroscopic Rings
      const gyroA = new THREE.Mesh(
        new THREE.TorusGeometry(2.55, 0.045, 24, 150),
        new THREE.MeshStandardMaterial({
          color: 0xeaf7ff,
          emissive: 0x1d70ad,
          emissiveIntensity: 0.5,
          metalness: 0.9,
          roughness: 0.14,
        }),
      );
      coreGroup.add(gyroA);

      const gyroB = new THREE.Mesh(
        new THREE.TorusGeometry(3.15, 0.024, 18, 160),
        new THREE.MeshBasicMaterial({ color: 0x8ed0ff, transparent: true, opacity: 0.44 }),
      );
      coreGroup.add(gyroB);

      const gyroC = new THREE.Mesh(
        new THREE.TorusGeometry(3.75, 0.015, 14, 160),
        new THREE.MeshBasicMaterial({ color: 0x56c7e8, transparent: true, opacity: 0.26 }),
      );
      coreGroup.add(gyroC);

      // 20 Floating 3D Equalizer Monoliths + Igloo-style crystalline shards
      const eqGroup = new THREE.Group();
      coreGroup.add(eqGroup);
      const eqBars = [];
      const barCount = window.innerWidth < 820 ? 10 : 20;
      const barGeo = new THREE.BoxGeometry(0.11, 0.78, 0.11);
      const barMat = new THREE.MeshStandardMaterial({
        color: 0xc5e8ff,
        emissive: 0x1c79ba,
        emissiveIntensity: 0.58,
        metalness: 0.78,
        roughness: 0.16,
        transparent: true,
        opacity: 0.86,
      });

      for (let i = 0; i < barCount; i += 1) {
        const angle = (i / barCount) * Math.PI * 2;
        const bar = new THREE.Mesh(barGeo, barMat);
        bar.userData = { angle, baseRadius: 2.7, phase: i * 0.62, tilt: ((i % 3) - 1) * 0.4 };
        eqGroup.add(bar);
        eqBars.push(bar);
      }

      // 280 Z-flythrough acoustic dust particles
      const pCount = window.innerWidth < 820 ? 100 : 280;
      const pPos = new Float32Array(pCount * 3);
      for (let i = 0; i < pCount; i += 1) {
        pPos[i * 3] = (Math.random() - 0.5) * 28;
        pPos[i * 3 + 1] = (Math.random() - 0.5) * 18;
        pPos[i * 3 + 2] = (Math.random() - 0.5) * 22 - 4;
      }
      const pGeo = new THREE.BufferGeometry();
      pGeo.setAttribute("position", new THREE.BufferAttribute(pPos, 3));
      const particles = new THREE.Points(
        pGeo,
        new THREE.PointsMaterial({ color: 0xaad9ff, size: 0.065, transparent: true, opacity: 0.56 }),
      );
      scene.add(particles);

      const resize = () => {
        const w = window.innerWidth;
        const h = window.innerHeight;
        camera.aspect = w / h;
        camera.updateProjectionMatrix();
        renderer.setSize(w, h, false);
        coreGroup.scale.setScalar(w < 820 ? 0.6 : 1);
      };
      resize();
      window.addEventListener("resize", resize);

      window.addEventListener("pointermove", (e) => {
        pointerX = (e.clientX / window.innerWidth) * 2 - 1;
        pointerY = (e.clientY / window.innerHeight) * 2 - 1;
      });

      const renderFrame = (t) => {
        const sec = t * 0.001;
        const climaxPull = Math.max(0, (scrollProgress - 0.82) / 0.18);
        const explode = Math.sin(scrollProgress * Math.PI) * (1 - climaxPull * 0.85);
        const velBoost = Math.min(3.2, Math.abs(scrollVelocity) * 0.02);

        const targetX =
          window.innerWidth < 820
            ? 0
            : Math.cos(scrollProgress * Math.PI * 2.5) * 3.4 * (1 - climaxPull);
        const targetY = Math.sin(scrollProgress * Math.PI * 2) * 1.2 + Math.sin(sec * 0.85) * 0.24;
        const targetZ = -3.8 - explode * 1.4 + climaxPull * 1.6;

        coreGroup.position.x += (targetX - coreGroup.position.x) * 0.07;
        coreGroup.position.y += (targetY - coreGroup.position.y) * 0.07;
        coreGroup.position.z += (targetZ - coreGroup.position.z) * 0.07;

        knot.rotation.x = sec * 0.36 + pointerY * 0.5 + scrollProgress * 6.0;
        knot.rotation.y = sec * 0.48 + pointerX * 0.6 + scrollProgress * 8.0;
        knot.scale.setScalar(1 + Math.sin(sec * 2.4) * 0.045 + velBoost * 0.09 + climaxPull * 0.22);

        gyroA.rotation.set(Math.PI / 2.3 + scrollProgress * 2.2, 0.2, -sec * 0.8 - scrollProgress * 4.8);
        gyroB.rotation.set(Math.PI / 3.1, -0.5 + scrollProgress * 3.2, sec * 0.55 + scrollProgress * 3.6);
        gyroC.rotation.set(-Math.PI / 4 - scrollProgress * 2.8, 0.6, -sec * 0.4);

        eqGroup.rotation.y = sec * 0.48 + scrollProgress * 4.4;
        eqGroup.rotation.x = 0.3 + scrollProgress * 1.5;
        for (let i = 0; i < eqBars.length; i += 1) {
          const bar = eqBars[i];
          const d = bar.userData;
          const r = d.baseRadius + explode * 2.8 + velBoost * 0.65;
          const wave = 0.5 + Math.abs(Math.sin(sec * 3.6 + d.phase + scrollProgress * 10)) * 1.75;
          bar.position.set(
            Math.cos(d.angle) * r,
            Math.sin(sec * 2.2 + d.phase) * (0.3 + explode * 1.25),
            Math.sin(d.angle) * r,
          );
          bar.scale.y = wave + velBoost * 0.55;
          bar.rotation.z = d.tilt + explode * 0.85;
          bar.lookAt(0, 0, 0);
        }

        particles.rotation.y = sec * 0.05 + pointerX * 0.1 + scrollProgress * 1.1;
        particles.rotation.x = pointerY * 0.07;
        particles.position.z = scrollProgress * 8.5;

        const targetCamZ = 12.4 - Math.sin(scrollProgress * Math.PI) * 1.6 - climaxPull * 1.4;
        camera.position.x += (pointerX * 0.9 - camera.position.x) * 0.05;
        camera.position.y += (0.2 - pointerY * 0.55 - camera.position.y) * 0.05;
        camera.position.z += (targetCamZ - camera.position.z) * 0.05;
        camera.lookAt(coreGroup.position.x * 0.25, coreGroup.position.y * 0.25, -1.4);

        scrollVelocity *= 0.9;
        renderer.render(scene, camera);
      };

      if (reduced) {
        renderFrame(1500);
      } else {
        const startLoop = () => {
          if (rafId) return;
          const tick = (t) => {
            renderFrame(t);
            rafId = window.requestAnimationFrame(tick);
          };
          rafId = window.requestAnimationFrame(tick);
        };
        const stopLoop = () => {
          if (!rafId) return;
          window.cancelAnimationFrame(rafId);
          rafId = 0;
        };
        document.addEventListener("visibilitychange", () => {
          if (document.hidden) stopLoop();
          else startLoop();
        });
        startLoop();
      }
    } catch {
      // Fallback CSS ocean ambient stays visible.
    }
  }

  if (!window.gsap || reduced) {
    return;
  }

  const gsap = window.gsap;
  if (window.ScrollTrigger) {
    gsap.registerPlugin(window.ScrollTrigger);
  }

  // --- Lenis Smooth Momentum synced to GSAP ---
  if (window.Lenis) {
    lenis = new window.Lenis({
      duration: 1.25,
      easing: (t) => Math.min(1, 1.001 - Math.pow(2, -10 * t)),
      smoothWheel: true,
    });
    if (window.ScrollTrigger) {
      lenis.on("scroll", (e) => {
        scrollVelocity = e.velocity || 0;
        window.ScrollTrigger.update();
      });
    }
    gsap.ticker.add((time) => {
      lenis.raf(time * 1000);
    });
    gsap.ticker.lagSmoothing(0);
  }

  // --- ACT 1: Anti-Mainstream Char-by-Char 3D Hero Tumble ---
  const heroTl = gsap.timeline({ defaults: { ease: "expo.out" } });
  heroTl
    .from(".k-char", {
      yPercent: 140,
      rotateX: -95,
      rotateZ: (i) => (i % 2 === 0 ? -16 : 16),
      scale: 0.6,
      opacity: 0,
      duration: 1.15,
      stagger: 0.08,
    })
    .add(() => {
      scrambleReveal(document.querySelector(".hero-subline"));
    }, "-=0.65")
    .from(".hero-reveal", { y: 36, opacity: 0, duration: 0.8, stagger: 0.1 }, "-=0.55")
    .from(
      "#hero-stage-3d",
      {
        y: 110,
        scale: 0.8,
        rotateX: 28,
        opacity: 0,
        duration: 1.25,
      },
      "-=0.55",
    )
    .from(
      ".hotspot",
      {
        scale: 0,
        opacity: 0,
        duration: 0.55,
        stagger: 0.09,
        ease: "back.out(1.9)",
      },
      "-=0.45",
    );

  // Magnetic CTA buttons
  document.querySelectorAll(".magnetic").forEach((btn) => {
    btn.addEventListener("pointermove", (e) => {
      const rect = btn.getBoundingClientRect();
      const dx = (e.clientX - (rect.left + rect.width / 2)) * 0.26;
      const dy = (e.clientY - (rect.top + rect.height / 2)) * 0.3;
      gsap.to(btn, { x: dx, y: dy, duration: 0.2, ease: "power2.out" });
    });
    btn.addEventListener("pointerleave", () => {
      gsap.to(btn, { x: 0, y: 0, duration: 0.55, ease: "elastic.out(1, 0.38)" });
    });
  });

  if (!window.ScrollTrigger) return;
  const ScrollTrigger = window.ScrollTrigger;

  // Global reading spine + Dynamic Island live chapter tracker + Lusion velocity skew
  const kineticLines = [
    document.getElementById("k-line-1"),
    document.getElementById("k-line-2"),
    document.getElementById("k-line-3"),
  ];
  const railCards = Array.from(document.querySelectorAll(".rail-card"));

  ScrollTrigger.create({
    trigger: document.body,
    start: "top top",
    end: "bottom bottom",
    scrub: true,
    onUpdate: (self) => {
      scrollProgress = self.progress;
      gsap.set("#scroll-spine-fill", { scaleY: self.progress });
      const skew = Math.max(-14, Math.min(14, scrollVelocity * 0.28));
      kineticLines.forEach((line, i) => {
        if (line) gsap.set(line, { skewX: i % 2 === 0 ? skew : -skew });
      });
      railCards.forEach((card) => {
        gsap.set(card, { skewX: Math.max(-9, Math.min(9, scrollVelocity * 0.16)) });
      });
    },
  });

  // Update the top Dynamic Island HUD text dynamically as each chapter enters view
  document.querySelectorAll("[data-chapter-name]").forEach((sec) => {
    const label = sec.getAttribute("data-chapter-name");
    ScrollTrigger.create({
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

  // Trigger audio-telemetry scramble decode on section headlines
  document.querySelectorAll(".scramble-head, .climax-title").forEach((el) => {
    ScrollTrigger.create({
      trigger: el,
      start: "top 86%",
      once: true,
      onEnter: () => scrambleReveal(el),
    });
  });

  // Kinetic 3-row opposing scroll velocity theater
  gsap.fromTo("#k-line-1", { xPercent: 5 }, { xPercent: -32, ease: "none", scrollTrigger: { trigger: ".kinetic-theater", start: "top bottom", end: "bottom top", scrub: 0.35 } });
  gsap.fromTo("#k-line-2", { xPercent: -28 }, { xPercent: 6, ease: "none", scrollTrigger: { trigger: ".kinetic-theater", start: "top bottom", end: "bottom top", scrub: 0.35 } });
  gsap.fromTo("#k-line-3", { xPercent: 8 }, { xPercent: -28, ease: "none", scrollTrigger: { trigger: ".kinetic-theater", start: "top bottom", end: "bottom top", scrub: 0.35 } });

  // Desktop Pinned 3D Sequences (Igloo Exploded Teardown + Island Morph + ToyFight Horizontal Rail)
  if (isDesktop()) {
    // ACT 2: Igloo-style Exploded 3D Z-Stack Teardown
    const layerItems = Array.from(document.querySelectorAll(".layer-item"));
    const expTl = gsap.timeline({
      scrollTrigger: {
        trigger: "#teardown",
        start: "top top",
        end: "+=2400",
        pin: ".teardown-pin",
        scrub: 0.65,
        invalidateOnRefresh: true,
        onUpdate: (self) => {
          const idx = self.progress < 0.33 ? 0 : self.progress < 0.68 ? 1 : 2;
          layerItems.forEach((li, i) => li.classList.toggle("is-active", i === idx));
        },
      },
    });

    expTl
      .fromTo(
        "#exploded-stack",
        { rotateX: 0, rotateY: 0, rotateZ: 0, scale: 0.92 },
        { rotateX: 46, rotateY: -22, rotateZ: 18, scale: 0.88, duration: 0.5 },
        0,
      )
      .to("#exp-island", { z: 165, y: -56, scale: 1.08, duration: 0.5 }, 0.1)
      .to("#exp-ui", { z: 45, y: 0, opacity: 0.94, duration: 0.5 }, 0.1)
      .to("#exp-core", { z: -135, y: 76, duration: 0.5 }, 0.1)
      .to("#exploded-stack", { rotateX: 22, rotateY: 16, rotateZ: -6, scale: 0.96, duration: 0.5 }, 0.55)
      .to("#exp-island", { z: 210, y: -74, duration: 0.45 }, 0.55)
      .to("#exp-core", { z: -165, y: 96, duration: 0.45 }, 0.55);

    // ACT 3: Pinned Win32 Dynamic Island 3D Bloom
    const islandTl = gsap.timeline({
      scrollTrigger: {
        trigger: "#island-deep",
        start: "top top",
        end: "+=1900",
        pin: ".island-pin",
        scrub: 0.55,
        invalidateOnRefresh: true,
        onUpdate: (self) => {
          const idx = self.progress < 0.28 ? 0 : self.progress < 0.64 ? 1 : 2;
          setIslandDemoState(idx, false);
        },
      },
    });

    islandTl
      .fromTo("#di-sliver-stage", { y: -12, opacity: 0.85 }, { y: 0, opacity: 1, duration: 0.26 }, 0)
      .fromTo("#di-sliver", { scaleX: 0.6 }, { scaleX: 1, duration: 0.26 }, 0)
      .fromTo(
        "#di-pill",
        { y: 36, scale: 0.88, rotateX: 20, opacity: 0.28 },
        { y: 0, scale: 1, rotateX: 0, opacity: 1, duration: 0.36 },
        0.24,
      )
      .fromTo(
        "#di-expanded",
        { y: 52, scale: 0.86, rotateX: -18, opacity: 0.22 },
        { y: 0, scale: 1, rotateX: 0, opacity: 1, duration: 0.42 },
        0.54,
      );

    // ACT 4: ToyFight / Locomotive Pinned Horizontal 3D Skew Gallery
    const rail = document.getElementById("horizontal-rail");
    if (rail) {
      gsap.to(rail, {
        x: () => -(rail.scrollWidth - window.innerWidth + 140),
        ease: "none",
        scrollTrigger: {
          trigger: "#gallery",
          start: "top top",
          end: () => `+=${Math.max(1800, rail.scrollWidth * 0.85)}`,
          pin: ".gallery-pin",
          scrub: 0.75,
          invalidateOnRefresh: true,
        },
      });
    }
  }

  // ACT 5: Explosive 3D Architecture Cards
  gsap.from(".feature-card", {
    y: 96,
    opacity: 0,
    scale: 0.86,
    rotateX: 24,
    duration: 0.9,
    stagger: 0.1,
    ease: "expo.out",
    scrollTrigger: {
      trigger: ".feature-rows",
      start: "top 82%",
      once: true,
    },
  });

  // --- Product Film Controls & Viewport-Aware Playback ---
  const filmVideo = document.getElementById("muse-film");
  const filmPlayBtn = document.getElementById("film-play-btn");
  const filmMuteBtn = document.getElementById("film-mute-btn");
  const filmFsBtn = document.getElementById("film-fs-btn");
  const filmProgressFill = document.getElementById("film-progress-fill");

  if (filmVideo) {
    const syncFilmButtons = () => {
      if (filmPlayBtn) filmPlayBtn.textContent = filmVideo.paused ? "Play" : "Pause";
      if (filmMuteBtn) {
        filmMuteBtn.textContent = filmVideo.muted ? "Sound Off" : "Sound On";
        filmMuteBtn.classList.toggle("is-accent", !filmVideo.muted);
      }
    };

    const togglePlay = () => {
      if (filmVideo.paused) {
        filmVideo.play().catch(() => {});
      } else {
        filmVideo.pause();
      }
    };

    filmVideo.addEventListener("click", togglePlay);
    filmVideo.addEventListener("play", syncFilmButtons);
    filmVideo.addEventListener("pause", syncFilmButtons);
    filmVideo.addEventListener("volumechange", syncFilmButtons);
    filmVideo.addEventListener("timeupdate", () => {
      if (!filmProgressFill || !filmVideo.duration) return;
      const pct = Math.min(100, Math.max(0, (filmVideo.currentTime / filmVideo.duration) * 100));
      filmProgressFill.style.width = `${pct.toFixed(2)}%`;
    });

    if (filmPlayBtn) filmPlayBtn.addEventListener("click", togglePlay);
    if (filmMuteBtn) {
      filmMuteBtn.addEventListener("click", () => {
        filmVideo.muted = !filmVideo.muted;
        if (!filmVideo.muted && filmVideo.paused) {
          filmVideo.play().catch(() => {});
        }
        syncFilmButtons();
      });
    }
    if (filmFsBtn) {
      filmFsBtn.addEventListener("click", () => {
        if (filmVideo.requestFullscreen) filmVideo.requestFullscreen().catch(() => {});
      });
    }

    if ("IntersectionObserver" in window && !reduced) {
      const filmObserver = new IntersectionObserver(
        (entries) => {
          entries.forEach((entry) => {
            if (entry.isIntersecting && entry.intersectionRatio >= 0.4) {
              filmVideo.play().catch(() => {});
            } else if (!entry.isIntersecting && !filmVideo.paused) {
              filmVideo.pause();
            }
          });
        },
        { threshold: [0, 0.4] },
      );
      filmObserver.observe(filmVideo);
    }

    syncFilmButtons();
  }

  // ACT 6: Show-Stopping Final GitHub Climax
  gsap.from("#github-climax", {
    y: 110,
    opacity: 0,
    scale: 0.84,
    clipPath: "inset(16% 8% 16% 8% round 30px)",
    duration: 1.2,
    ease: "expo.out",
    scrollTrigger: {
      trigger: "#github",
      start: "top 82%",
      once: true,
    },
  });
})();
