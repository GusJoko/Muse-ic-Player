(() => {
  document.documentElement.classList.add("js");
  const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  const isDesktop = () => window.matchMedia("(min-width: 961px)").matches;

  // --- Shared Walkthrough Chapter State ---
  const pills = Array.from(document.querySelectorAll(".chapter-pill"));
  const panels = Array.from(document.querySelectorAll(".chapter-panel"));
  const slides = Array.from(document.querySelectorAll(".deck-slide"));
  const chapterProgressFill = document.getElementById("chapter-progress-fill");
  let activeChapter = 0;

  const setChapter = (index) => {
    const clamped = Math.max(0, Math.min(slides.length - 1, index));
    if (clamped === activeChapter && panels[clamped]?.classList.contains("is-active")) {
      return;
    }
    activeChapter = clamped;
    pills.forEach((pill, i) => {
      const on = i === clamped;
      pill.classList.toggle("active", on);
      pill.setAttribute("aria-selected", String(on));
    });
    panels.forEach((panel, i) => {
      const on = i === clamped;
      panel.classList.toggle("is-active", on);
      if (on && window.gsap && !reduced) {
        window.gsap.fromTo(
          panel,
          { y: 20, opacity: 0 },
          { y: 0, opacity: 1, duration: 0.42, ease: "power3.out" },
        );
      }
    });
    slides.forEach((slide, i) => {
      slide.classList.toggle("is-active", i === clamped);
    });
    if (chapterProgressFill) {
      chapterProgressFill.style.transform = `scaleX(${(clamped + 1) / slides.length})`;
    }
  };

  pills.forEach((pill, idx) => {
    pill.addEventListener("click", () => setChapter(idx));
  });

  // --- Shared Dynamic Island Step State ---
  const islandSteps = Array.from(document.querySelectorAll(".island-step"));
  const setIslandStep = (idx) => {
    islandSteps.forEach((step, i) => {
      step.classList.toggle("is-active", i === idx);
    });
  };

  // --- Cursor Spotlight + Bold 3D Card Tilt ---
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
        const rx = ((e.clientY - rect.top) / rect.height - 0.5) * -12;
        const ry = ((e.clientX - rect.left) / rect.width - 0.5) * 14;
        window.gsap.to(card, {
          rotateX: rx,
          rotateY: ry,
          duration: 0.25,
          ease: "power2.out",
          transformPerspective: 900,
        });
      });
      card.addEventListener("pointerleave", () => {
        if (!window.gsap) return;
        window.gsap.to(card, {
          rotateX: 0,
          rotateY: 0,
          duration: 0.55,
          ease: "elastic.out(1, 0.5)",
        });
      });
    });

    const deck = document.getElementById("screen-deck");
    if (deck) {
      deck.addEventListener("pointermove", (e) => {
        if (!window.gsap) return;
        const rect = deck.getBoundingClientRect();
        const rx = ((e.clientY - rect.top) / rect.height - 0.5) * -8;
        const ry = ((e.clientX - rect.left) / rect.width - 0.5) * 10;
        window.gsap.to(deck, {
          rotateX: rx,
          rotateY: ry,
          duration: 0.3,
          ease: "power2.out",
        });
      });
      deck.addEventListener("pointerleave", () => {
        if (!window.gsap) return;
        window.gsap.to(deck, { rotateX: 0, rotateY: 0, duration: 0.6, ease: "power3.out" });
      });
    }
  }

  // --- Show-Stopping 3D Liquid-Glass Acoustic Sculpture + Exploding Equalizer Halo (Three.js) ---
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
      const camera = new THREE.PerspectiveCamera(45, window.innerWidth / window.innerHeight, 0.1, 100);
      camera.position.set(0, 0.25, 9.2);

      // High-contrast studio lighting
      scene.add(new THREE.AmbientLight(0x8ed0ff, 0.72));

      const keyLight = new THREE.DirectionalLight(0xf2f8ff, 2.6);
      keyLight.position.set(6, 7, 8);
      scene.add(keyLight);

      const tealRim = new THREE.PointLight(0x28b8d6, 4.2, 32);
      tealRim.position.set(-6, -3, 4);
      scene.add(tealRim);

      const skyLight = new THREE.PointLight(0x8ed0ff, 3.6, 28);
      skyLight.position.set(3, 6, 3);
      scene.add(skyLight);

      const sculpture = new THREE.Group();
      sculpture.position.set(2.5, 0.4, -1.2);
      scene.add(sculpture);

      // 1) Central morphing liquid-glass torus knot
      const knot = new THREE.Mesh(
        new THREE.TorusKnotGeometry(1.65, 0.28, 180, 32, 2, 3),
        new THREE.MeshPhysicalMaterial({
          color: 0x3ba2de,
          emissive: 0x0a2b49,
          roughness: 0.12,
          metalness: 0.28,
          clearcoat: 1.0,
          clearcoatRoughness: 0.06,
          transparent: true,
          opacity: 0.88,
        }),
      );
      sculpture.add(knot);

      // 2) 3 Counter-rotating gyroscopic chrome/sky rings
      const gyroA = new THREE.Mesh(
        new THREE.TorusGeometry(2.35, 0.045, 24, 140),
        new THREE.MeshStandardMaterial({
          color: 0xe6f5ff,
          emissive: 0x1d6ea8,
          emissiveIntensity: 0.45,
          metalness: 0.9,
          roughness: 0.14,
        }),
      );
      gyroA.rotation.x = Math.PI / 2.4;
      sculpture.add(gyroA);

      const gyroB = new THREE.Mesh(
        new THREE.TorusGeometry(2.85, 0.025, 18, 150),
        new THREE.MeshBasicMaterial({
          color: 0x8ed0ff,
          transparent: true,
          opacity: 0.42,
        }),
      );
      gyroB.rotation.set(Math.PI / 3.2, -0.5, 0.2);
      sculpture.add(gyroB);

      const gyroC = new THREE.Mesh(
        new THREE.TorusGeometry(3.35, 0.016, 14, 160),
        new THREE.MeshBasicMaterial({
          color: 0x56c7e8,
          transparent: true,
          opacity: 0.26,
        }),
      );
      gyroC.rotation.set(-Math.PI / 4, 0.65, -0.3);
      sculpture.add(gyroC);

      // 3) 18 Floating 3D Equalizer Monolith Bars (explode outward mid-scroll, reconverge at Download Climax)
      const eqGroup = new THREE.Group();
      sculpture.add(eqGroup);
      const eqBars = [];
      const barCount = window.innerWidth < 820 ? 10 : 18;
      const barGeo = new THREE.BoxGeometry(0.11, 0.72, 0.11);
      const barMat = new THREE.MeshStandardMaterial({
        color: 0xbde4ff,
        emissive: 0x1c79ba,
        emissiveIntensity: 0.55,
        metalness: 0.75,
        roughness: 0.18,
        transparent: true,
        opacity: 0.85,
      });

      for (let i = 0; i < barCount; i += 1) {
        const angle = (i / barCount) * Math.PI * 2;
        const bar = new THREE.Mesh(barGeo, barMat);
        bar.userData = {
          angle,
          baseRadius: 2.55,
          phase: i * 0.65,
          tilt: ((i % 3) - 1) * 0.35,
        };
        eqGroup.add(bar);
        eqBars.push(bar);
      }

      // 4) Deep-space starlight / acoustic dust field with Z-flythrough
      const particleCount = window.innerWidth < 820 ? 90 : 240;
      const positions = new Float32Array(particleCount * 3);
      for (let i = 0; i < particleCount; i += 1) {
        positions[i * 3] = (Math.random() - 0.5) * 24;
        positions[i * 3 + 1] = (Math.random() - 0.5) * 16;
        positions[i * 3 + 2] = (Math.random() - 0.5) * 16 - 2;
      }
      const pGeo = new THREE.BufferGeometry();
      pGeo.setAttribute("position", new THREE.BufferAttribute(positions, 3));
      const particles = new THREE.Points(
        pGeo,
        new THREE.PointsMaterial({
          color: 0x9fd8ff,
          size: 0.06,
          transparent: true,
          opacity: 0.52,
        }),
      );
      scene.add(particles);

      const resize = () => {
        const w = window.innerWidth;
        const h = window.innerHeight;
        camera.aspect = w / h;
        camera.updateProjectionMatrix();
        renderer.setSize(w, h, false);
        sculpture.scale.setScalar(w < 820 ? 0.62 : 1);
      };
      resize();
      window.addEventListener("resize", resize);

      window.addEventListener("pointermove", (e) => {
        pointerX = (e.clientX / window.innerWidth) * 2 - 1;
        pointerY = (e.clientY / window.innerHeight) * 2 - 1;
      });

      const renderFrame = (t) => {
        const sec = t * 0.001;
        // Dramatic figure-8 orbital travel across chapters, snapping center-stage behind the Download Climax
        const climaxPull = Math.max(0, (scrollProgress - 0.8) / 0.2);
        const explode = Math.sin(scrollProgress * Math.PI) * (1 - climaxPull * 0.85);
        const sweepX =
          window.innerWidth < 820
            ? 0
            : Math.cos(scrollProgress * Math.PI * 2.2) * 3.1 * (1 - climaxPull);
        const sweepY = Math.sin(scrollProgress * Math.PI * 1.8) * 1.15 + Math.sin(sec * 0.9) * 0.22;
        const sweepZ = -1.2 - explode * 1.4 + climaxPull * 2.1;

        sculpture.position.x += (sweepX - sculpture.position.x) * 0.07;
        sculpture.position.y += (sweepY - sculpture.position.y) * 0.07;
        sculpture.position.z += (sweepZ - sculpture.position.z) * 0.07;

        const velBoost = Math.min(2.5, Math.abs(scrollVelocity) * 0.015);
        knot.rotation.x = sec * 0.34 + pointerY * 0.45 + scrollProgress * 4.8;
        knot.rotation.y = sec * 0.44 + pointerX * 0.55 + scrollProgress * 6.4;
        knot.scale.setScalar(1 + Math.sin(sec * 2.2) * 0.04 + velBoost * 0.08 + climaxPull * 0.18);

        gyroA.rotation.z = -sec * 0.7 - scrollProgress * 4.0;
        gyroA.rotation.x = Math.PI / 2.4 + scrollProgress * 1.8;
        gyroB.rotation.z = sec * 0.45 + scrollProgress * 3.2;
        gyroB.rotation.y = -0.5 + scrollProgress * 2.6;
        gyroC.rotation.x = -Math.PI / 4 - scrollProgress * 2.4;
        gyroC.rotation.z = -sec * 0.35;

        // Equalizer bars ripple like live audio & explode radially during mid-page scroll
        eqGroup.rotation.y = sec * 0.42 + scrollProgress * 3.6;
        eqGroup.rotation.x = 0.35 + scrollProgress * 1.2;
        for (let i = 0; i < eqBars.length; i += 1) {
          const bar = eqBars[i];
          const d = bar.userData;
          const radius = d.baseRadius + explode * 2.25 + velBoost * 0.45;
          const wave = 0.55 + Math.abs(Math.sin(sec * 3.2 + d.phase + scrollProgress * 8)) * 1.55;
          bar.position.set(
            Math.cos(d.angle) * radius,
            Math.sin(sec * 2.0 + d.phase) * (0.28 + explode * 0.9),
            Math.sin(d.angle) * radius,
          );
          bar.scale.y = wave + velBoost * 0.5;
          bar.rotation.z = d.tilt + explode * 0.7;
          bar.lookAt(0, 0, 0);
        }

        particles.rotation.y = sec * 0.045 + pointerX * 0.08 + scrollProgress * 0.8;
        particles.rotation.x = pointerY * 0.06;
        particles.position.z = scrollProgress * 5.2;

        // Sweeping 3D camera choreography
        const targetCamZ = 9.0 - Math.sin(scrollProgress * Math.PI) * 1.6 - climaxPull * 1.8;
        camera.position.x += (pointerX * 0.75 - camera.position.x) * 0.05;
        camera.position.y += (0.25 - pointerY * 0.45 - camera.position.y) * 0.05;
        camera.position.z += (targetCamZ - camera.position.z) * 0.05;
        camera.lookAt(sculpture.position.x * 0.25, sculpture.position.y * 0.25, -1.2);

        scrollVelocity *= 0.9;
        renderer.render(scene, camera);
      };

      if (reduced) {
        renderFrame(1400);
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
      // Graceful CSS fallback if WebGL is unavailable.
    }
  }

  if (!window.gsap || reduced) {
    return;
  }

  const gsap = window.gsap;
  if (window.ScrollTrigger) {
    gsap.registerPlugin(window.ScrollTrigger);
  }

  // --- Lenis Heavy-Momentum Smooth Scroll synced to GSAP Ticker ---
  let lenis = null;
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

    document.querySelectorAll('a[href^="#"]').forEach((anchor) => {
      anchor.addEventListener("click", (e) => {
        const id = anchor.getAttribute("href");
        if (!id || id === "#") return;
        const target = document.querySelector(id);
        if (!target) return;
        e.preventDefault();
        lenis.scrollTo(target, { offset: -64 });
      });
    });
  }

  // --- Act 1: Dramatic 3D Kinetic Hero Entrance ---
  const heroTl = gsap.timeline({ defaults: { ease: "power4.out" } });
  heroTl
    .from(".reveal-line", {
      yPercent: 125,
      rotateX: -65,
      opacity: 0,
      duration: 1.05,
      stagger: 0.14,
    })
    .from(
      ".hero-reveal",
      {
        y: 34,
        opacity: 0,
        duration: 0.78,
        stagger: 0.1,
      },
      "-=0.58",
    )
    .from(
      "#hero-stage",
      {
        y: 96,
        opacity: 0,
        scale: 0.84,
        rotateX: 24,
        duration: 1.15,
        ease: "expo.out",
      },
      "-=0.52",
    );

  // Magnetic CTA pull
  document.querySelectorAll(".magnetic").forEach((btn) => {
    btn.addEventListener("pointermove", (e) => {
      const rect = btn.getBoundingClientRect();
      const dx = (e.clientX - (rect.left + rect.width / 2)) * 0.24;
      const dy = (e.clientY - (rect.top + rect.height / 2)) * 0.28;
      gsap.to(btn, { x: dx, y: dy, duration: 0.22, ease: "power2.out" });
    });
    btn.addEventListener("pointerleave", () => {
      gsap.to(btn, { x: 0, y: 0, duration: 0.55, ease: "elastic.out(1, 0.38)" });
    });
  });

  if (!window.ScrollTrigger) return;
  const ScrollTrigger = window.ScrollTrigger;

  // Global reading spine + 3D driver
  ScrollTrigger.create({
    trigger: document.body,
    start: "top top",
    end: "bottom bottom",
    scrub: true,
    onUpdate: (self) => {
      scrollProgress = self.progress;
      gsap.set("#scroll-spine-fill", { scaleY: self.progress });
    },
  });

  // Dramatic 3D perspective hero stage sweep on scroll
  gsap.fromTo(
    "#hero-stage",
    { rotateX: 20, rotateY: -6, scale: 0.9 },
    {
      rotateX: 0,
      rotateY: 0,
      scale: 1.03,
      ease: "none",
      scrollTrigger: {
        trigger: ".hero",
        start: "top top",
        end: "bottom 35%",
        scrub: 0.5,
        invalidateOnRefresh: true,
      },
    },
  );

  // Giant counter-scrolling kinetic typography rows
  gsap.fromTo(
    "#kinetic-row-1",
    { xPercent: 4 },
    {
      xPercent: -26,
      ease: "none",
      scrollTrigger: {
        trigger: ".kinetic-band",
        start: "top bottom",
        end: "bottom top",
        scrub: 0.4,
      },
    },
  );

  gsap.fromTo(
    "#kinetic-row-2",
    { xPercent: -24 },
    {
      xPercent: 4,
      ease: "none",
      scrollTrigger: {
        trigger: ".kinetic-band",
        start: "top bottom",
        end: "bottom top",
        scrub: 0.4,
      },
    },
  );

  // Act 2: Dramatic statement clip-wipe + scale entrance
  gsap.fromTo(
    "#statement-head",
    { clipPath: "inset(0 100% 0 0)", x: -48, scale: 0.96 },
    {
      clipPath: "inset(0 0% 0 0)",
      x: 0,
      scale: 1,
      ease: "none",
      scrollTrigger: {
        trigger: "#intro",
        start: "top 86%",
        end: "top 30%",
        scrub: 0.5,
      },
    },
  );

  gsap.from("#statement-body", {
    y: 44,
    opacity: 0,
    duration: 0.9,
    ease: "power3.out",
    scrollTrigger: {
      trigger: "#statement-body",
      start: "top 84%",
      once: true,
    },
  });

  // Act 3 & Act 4: Desktop Pinned Chapters with bold 3D depth
  if (isDesktop()) {
    ScrollTrigger.create({
      trigger: "#walkthrough",
      start: "top 64px",
      end: "+=2600",
      pin: ".walkthrough-pin",
      scrub: true,
      invalidateOnRefresh: true,
      onUpdate: (self) => {
        const idx = Math.min(slides.length - 1, Math.floor(self.progress * slides.length));
        setChapter(idx);
        if (chapterProgressFill) {
          gsap.set(chapterProgressFill, { scaleX: Math.max(0.06, self.progress) });
        }
        // Subtle live 3D perspective sweep on the deck across chapters
        gsap.set("#screen-deck", {
          rotateY: (self.progress - 0.5) * -10,
          rotateX: Math.sin(self.progress * Math.PI * 2) * 3.5,
        });
      },
    });

    const islandTl = gsap.timeline({
      scrollTrigger: {
        trigger: "#island",
        start: "top 64px",
        end: "+=2000",
        pin: ".island-pin",
        scrub: 0.55,
        invalidateOnRefresh: true,
        onUpdate: (self) => {
          const step = self.progress < 0.28 ? 0 : self.progress < 0.62 ? 1 : 2;
          setIslandStep(step);
        },
      },
    });

    islandTl
      .fromTo(
        "#island-sliver-el",
        { scaleX: 0.25, y: -32, opacity: 0 },
        { scaleX: 1, y: 0, opacity: 1, duration: 0.28 },
        0,
      )
      .fromTo(
        "#island-pill-el",
        { y: 72, scale: 0.78, rotateX: 28, opacity: 0 },
        { y: 0, scale: 1, rotateX: 0, opacity: 1, duration: 0.36 },
        0.24,
      )
      .fromTo(
        "#island-expanded-el",
        { y: 110, scale: 0.76, rotateX: -24, opacity: 0 },
        { y: 0, scale: 1, rotateX: 0, opacity: 1, duration: 0.42 },
        0.54,
      );
  }

  // Act 5: Explosive 3D staggered architecture cards
  gsap.from("#arch-head", {
    y: 44,
    opacity: 0,
    duration: 0.85,
    ease: "power3.out",
    scrollTrigger: {
      trigger: "#architecture",
      start: "top 82%",
      once: true,
    },
  });

  gsap.from(".feature-card", {
    y: 86,
    opacity: 0,
    scale: 0.88,
    rotateX: 20,
    duration: 0.85,
    stagger: 0.1,
    ease: "expo.out",
    scrollTrigger: {
      trigger: ".feature-rows",
      start: "top 82%",
      once: true,
    },
  });

  // Act 6: Show-Stopping Download Climax Reveal
  gsap.from("#download-climax", {
    y: 96,
    opacity: 0,
    scale: 0.86,
    clipPath: "inset(14% 6% 14% 6% round 28px)",
    duration: 1.15,
    ease: "expo.out",
    scrollTrigger: {
      trigger: "#download",
      start: "top 82%",
      once: true,
    },
  });
})();
