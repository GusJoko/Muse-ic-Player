(() => {
  const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  // --- Interactive Screen Switcher ---
  const views = {
    live: {
      src: "./assets/app-live.png",
      alt: "Real Muse desktop app running on Windows 11 showing Listening Stats, playlists, Top Tracks, Top Artists, and the floating playback capsule",
      caption:
        "Real capture from Muse running on Windows 11: monthly Listening Stats, top tracks and artists stored strictly in local SQLite, and the floating Liquid Glass playback capsule.",
    },
    lyrics: {
      src: "./assets/now-playing-lyrics.png",
      alt: "Muse Now Playing view with word-synced lyrics, timing offset, and OPUS 48 kHz 141 kbps readout",
      caption:
        "Line- and word-synced lyrics with per-track timing offset, inline Romaji or Hangul romanization, and Indonesian or English translation cached locally in SQLite (FigCraft canvas).",
    },
    home: {
      src: "./assets/home.png",
      alt: "Muse Home screen showing the Blue Liquid Glass layout, Continue Listening card, song mixes, and floating playback capsule",
      caption:
        "Continue listening, song mixes, mood chips, and context actions floated over a deep ocean Blue Liquid Glass canvas with a compact bottom capsule (FigCraft canvas).",
    },
    library: {
      src: "./assets/library.png",
      alt: "Muse Library view showing lossless tracks, format badges, albums, artists, folders, and side lyrics panel",
      caption:
        "Browse local songs, albums, artists, and folders with real format badges alongside an overlay lyrics panel that never reflows your queue (FigCraft canvas).",
    },
    settings: {
      src: "./assets/settings-island.png",
      alt: "Muse Settings view showing Dynamic Island controls, opt-in streaming integrations, lyrics priority, and solid-black island previews",
      caption:
        "Control the native Win32 Dynamic Island, global hotkeys, opt-in streaming providers, 11-source lyrics priority, and blur performance from one screen (FigCraft canvas).",
    },
  };

  const viewImg = document.getElementById("view-img");
  const viewCaption = document.getElementById("view-caption");
  const tabs = document.querySelectorAll(".tab");

  tabs.forEach((tab) => {
    tab.addEventListener("click", () => {
      const key = tab.getAttribute("data-view");
      const next = views[key];
      if (!next || !viewImg || !viewCaption) return;

      tabs.forEach((t) => {
        const active = t === tab;
        t.classList.toggle("active", active);
        t.setAttribute("aria-selected", String(active));
      });

      if (window.gsap && !reduced) {
        window.gsap.to(viewImg, {
          opacity: 0,
          y: 12,
          scale: 0.985,
          duration: 0.16,
          ease: "power2.in",
          onComplete: () => {
            viewImg.src = next.src;
            viewImg.alt = next.alt;
            viewCaption.textContent = next.caption;
            window.gsap.fromTo(
              viewImg,
              { opacity: 0, y: -12, scale: 1.01 },
              { opacity: 1, y: 0, scale: 1, duration: 0.36, ease: "power3.out" },
            );
          },
        });
      } else {
        viewImg.src = next.src;
        viewImg.alt = next.alt;
        viewCaption.textContent = next.caption;
      }
    });
  });

  // --- Cursor Spotlight on Bento Cards & Closing Panel ---
  if (!reduced) {
    document.querySelectorAll(".spotlight").forEach((el) => {
      el.addEventListener("pointermove", (e) => {
        const rect = el.getBoundingClientRect();
        el.style.setProperty("--mx", `${e.clientX - rect.left}px`);
        el.style.setProperty("--my", `${e.clientY - rect.top}px`);
      });
    });
  }

  // --- Interactive 3D Liquid Glass Acoustic Sculpture (Three.js) ---
  const canvas = document.getElementById("scene-3d");
  let scrollProgress = 0;
  let pointerX = 0;
  let pointerY = 0;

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
      const camera = new THREE.PerspectiveCamera(42, window.innerWidth / window.innerHeight, 0.1, 100);
      camera.position.set(0, 0.2, 8.6);

      // Lighting tuned to Muse's deep ocean Blue Liquid Glass palette
      const ambientLight = new THREE.AmbientLight(0x8ed0ff, 0.65);
      scene.add(ambientLight);

      const keyLight = new THREE.DirectionalLight(0xf2f8ff, 2.1);
      keyLight.position.set(5, 6, 7);
      scene.add(keyLight);

      const rimLight = new THREE.PointLight(0x28a4c2, 3.2, 24);
      rimLight.position.set(-5, -2, 3);
      scene.add(rimLight);

      const topLight = new THREE.PointLight(0x8ed0ff, 2.6, 20);
      topLight.position.set(2, 5, 2);
      scene.add(topLight);

      // Sculptural floating glass rig (inspired by Spline SaaS hero objects)
      const sculpture = new THREE.Group();
      sculpture.position.set(2.4, 0.5, -1.6);
      scene.add(sculpture);

      // Outer translucent torus knot (fluid sound wave sculpture)
      const knotGeo = new THREE.TorusKnotGeometry(1.55, 0.26, 160, 28, 2, 3);
      const glassMat = new THREE.MeshPhysicalMaterial({
        color: 0x3b9ed6,
        emissive: 0x09243d,
        roughness: 0.14,
        metalness: 0.22,
        clearcoat: 1.0,
        clearcoatRoughness: 0.08,
        transparent: true,
        opacity: 0.86,
      });
      const knot = new THREE.Mesh(knotGeo, glassMat);
      sculpture.add(knot);

      // Inner chrome/icy-white core ring
      const innerGeo = new THREE.TorusGeometry(0.95, 0.055, 32, 120);
      const innerMat = new THREE.MeshStandardMaterial({
        color: 0xdff2ff,
        emissive: 0x206da8,
        emissiveIntensity: 0.35,
        metalness: 0.85,
        roughness: 0.16,
      });
      const innerRing = new THREE.Mesh(innerGeo, innerMat);
      innerRing.rotation.x = Math.PI / 2.6;
      sculpture.add(innerRing);

      // Second slender orbital ring
      const orbitGeo = new THREE.TorusGeometry(2.45, 0.02, 16, 140);
      const orbitMat = new THREE.MeshBasicMaterial({
        color: 0x8ed0ff,
        transparent: true,
        opacity: 0.32,
      });
      const orbitRing = new THREE.Mesh(orbitGeo, orbitMat);
      orbitRing.rotation.set(Math.PI / 3, -0.4, 0.2);
      sculpture.add(orbitRing);

      // Soft ambient starlight particles across viewport
      const particleCount = 140;
      const positions = new Float32Array(particleCount * 3);
      for (let i = 0; i < particleCount; i += 1) {
        positions[i * 3] = (Math.random() - 0.5) * 18;
        positions[i * 3 + 1] = (Math.random() - 0.5) * 12;
        positions[i * 3 + 2] = (Math.random() - 0.5) * 10 - 2;
      }
      const pGeo = new THREE.BufferGeometry();
      pGeo.setAttribute("position", new THREE.BufferAttribute(positions, 3));
      const pMat = new THREE.PointsMaterial({
        color: 0xaad9ff,
        size: 0.05,
        transparent: true,
        opacity: 0.45,
      });
      const particles = new THREE.Points(pGeo, pMat);
      scene.add(particles);

      const resize = () => {
        const w = window.innerWidth;
        const h = window.innerHeight;
        camera.aspect = w / h;
        camera.updateProjectionMatrix();
        renderer.setSize(w, h, false);
        sculpture.position.x = w < 820 ? 0 : 2.55;
        sculpture.scale.setScalar(w < 820 ? 0.68 : 1);
      };
      resize();
      window.addEventListener("resize", resize);

      window.addEventListener("pointermove", (e) => {
        pointerX = (e.clientX / window.innerWidth) * 2 - 1;
        pointerY = (e.clientY / window.innerHeight) * 2 - 1;
      });

      const renderFrame = (t) => {
        const sec = t * 0.001;
        const smoothX = window.innerWidth < 820 ? 0 : 2.55 - scrollProgress * 5.1;
        sculpture.position.x += (smoothX - sculpture.position.x) * 0.05;
        sculpture.position.y = 0.55 - scrollProgress * 1.1 + Math.sin(sec * 0.7) * 0.18;
        sculpture.position.z = -1.6 - scrollProgress * 1.8;

        knot.rotation.x = sec * 0.22 + pointerY * 0.24 + scrollProgress * 1.6;
        knot.rotation.y = sec * 0.31 + pointerX * 0.32 + scrollProgress * 2.2;
        innerRing.rotation.z = -sec * 0.45;
        orbitRing.rotation.z = sec * 0.18;
        particles.rotation.y = sec * 0.025 + pointerX * 0.05;
        particles.rotation.x = pointerY * 0.03;

        camera.position.x += (pointerX * 0.35 - camera.position.x) * 0.04;
        camera.position.y += (0.2 - pointerY * 0.25 - camera.position.y) * 0.04;
        camera.lookAt(0, 0, -1.5);

        renderer.render(scene, camera);
      };

      if (reduced) {
        renderFrame(1200);
      } else {
        const animate = (t) => {
          renderFrame(t);
          window.requestAnimationFrame(animate);
        };
        window.requestAnimationFrame(animate);
      }
    } catch {
      // Graceful fallback: ambient CSS ocean background stays visible if WebGL is unavailable.
    }
  }

  // --- Bold SaaS GSAP + ScrollTrigger Motion ---
  if (!window.gsap || reduced) {
    return;
  }

  const gsap = window.gsap;
  if (window.ScrollTrigger) {
    gsap.registerPlugin(window.ScrollTrigger);
  }

  // Hero kinetic entrance timeline
  const heroTl = gsap.timeline({ defaults: { ease: "power4.out" } });
  heroTl
    .from(".reveal-line", {
      yPercent: 112,
      duration: 0.9,
      stagger: 0.1,
    })
    .from(
      ".hero-reveal",
      {
        y: 26,
        opacity: 0,
        duration: 0.72,
        stagger: 0.08,
      },
      "-=0.52",
    )
    .from(
      "#hero-stage",
      {
        y: 64,
        opacity: 0,
        scale: 0.93,
        duration: 1.0,
        ease: "power3.out",
      },
      "-=0.45",
    );

  // Magnetic pull on primary/ghost CTAs
  document.querySelectorAll(".magnetic").forEach((btn) => {
    btn.addEventListener("pointermove", (e) => {
      const rect = btn.getBoundingClientRect();
      const dx = (e.clientX - (rect.left + rect.width / 2)) * 0.18;
      const dy = (e.clientY - (rect.top + rect.height / 2)) * 0.24;
      gsap.to(btn, { x: dx, y: dy, duration: 0.24, ease: "power2.out" });
    });
    btn.addEventListener("pointerleave", () => {
      gsap.to(btn, { x: 0, y: 0, duration: 0.45, ease: "elastic.out(1, 0.4)" });
    });
  });

  if (!window.ScrollTrigger) return;

  // Global scroll progress bar + 3D sculpture choreography driver
  window.ScrollTrigger.create({
    trigger: document.body,
    start: "top top",
    end: "bottom bottom",
    scrub: true,
    onUpdate: (self) => {
      scrollProgress = self.progress;
      gsap.set("#scroll-progress", { scaleX: self.progress });
    },
  });

  // 3D perspective hero screenshot flattens boldly as you scroll
  gsap.fromTo(
    "#hero-stage",
    { rotateX: 12, scale: 0.95 },
    {
      rotateX: 0,
      scale: 1,
      ease: "none",
      scrollTrigger: {
        trigger: ".hero",
        start: "top top",
        end: "bottom 42%",
        scrub: 0.6,
      },
    },
  );

  // Dynamic Island depth parallax
  gsap.from("#island-pill-card", {
    x: -44,
    y: 28,
    opacity: 0,
    duration: 0.85,
    ease: "power3.out",
    scrollTrigger: {
      trigger: "#island",
      start: "top 78%",
      once: true,
    },
  });

  gsap.from("#island-expanded-card", {
    x: 44,
    y: 44,
    opacity: 0,
    duration: 0.95,
    delay: 0.12,
    ease: "power3.out",
    scrollTrigger: {
      trigger: "#island",
      start: "top 78%",
      once: true,
    },
  });

  gsap.to("#island-pill-card", {
    y: -14,
    scrollTrigger: {
      trigger: "#island",
      start: "top bottom",
      end: "bottom top",
      scrub: 0.8,
    },
  });

  gsap.to("#island-expanded-card", {
    y: 12,
    scrollTrigger: {
      trigger: "#island",
      start: "top bottom",
      end: "bottom top",
      scrub: 0.8,
    },
  });

  // Section reveals
  gsap.utils.toArray(".scroll-reveal").forEach((el) => {
    gsap.from(el, {
      y: 36,
      opacity: 0,
      duration: 0.78,
      ease: "power3.out",
      scrollTrigger: {
        trigger: el,
        start: "top 84%",
        once: true,
      },
    });
  });

  // Staggered SaaS bento grid
  gsap.from(".bento-card", {
    y: 42,
    opacity: 0,
    scale: 0.96,
    duration: 0.65,
    stagger: 0.08,
    ease: "power3.out",
    scrollTrigger: {
      trigger: ".bento-grid",
      start: "top 82%",
      once: true,
    },
  });

  // Final download climax reveal once the user reaches the end of the story
  gsap.from("#download-climax", {
    y: 56,
    opacity: 0,
    scale: 0.94,
    duration: 0.95,
    ease: "power3.out",
    scrollTrigger: {
      trigger: "#download",
      start: "top 80%",
      once: true,
    },
  });
})();
