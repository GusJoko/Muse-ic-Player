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

  // --- Bilingual Dictionary (EN / ID — Everyday Listener-Friendly Copy) ---
  const I18N = {
    en: {
      "page.title": "Muse: Fast, Lightweight Windows Music Player",
      "ch.overview": "Overview",
      "ch.how": "How it works",
      "ch.island": "Floating Bar",
      "ch.gallery": "Screenshots",
      "ch.features": "Features",
      "ch.github": "GitHub",
      "nav.how": "How it works",
      "nav.island": "Floating Bar",
      "nav.gallery": "Screenshots",
      "nav.features": "Features",
      "nav.releases": "Releases",
      "hero.title": "Music, without the weight.",
      "hero.lead": "A fast Windows music player with live lyrics and a floating bar.",
      "hero.ctaPrimary": "Get Muse on GitHub",
      "hero.ctaSecondary": "View Releases",
      "hero.meta": "Free for Windows 10 & 11, one-click installer, open source",
      "hero.tabFilm": "Watch Preview",
      "hero.tabLive": "Live App Screen",
      "hero.captionDesktop": "Real Windows 11 screen. Click any pin to jump straight to that feature.",
      "hero.captionMobile": "Real Windows 11 screen showing your monthly recap and player bar.",
      "film.play": "Play",
      "film.pause": "Pause",
      "film.soundOff": "Sound Off",
      "film.soundOn": "Sound On",
      "film.fullscreen": "Fullscreen",
      "hotspot.island": "Floating Bar",
      "hotspot.stats": "Monthly Recap",
      "hotspot.lyrics": "Live Lyrics",
      "hotspot.engine": "Light on RAM",
      "layers.title": "Built to stay fast and quiet.",
      "layers.body":
        "Music keeps playing smoothly even when you close the window to the tray. No lag, no heavy memory drain, and zero interruptions.",
      "layers.l0Title": "Floating Mini Player",
      "layers.l0Desc": "Always ready at the top of your screen without slowing down your PC.",
      "layers.l1Title": "Clean Glass Interface",
      "layers.l1Desc": "Browse songs, follow word-by-word lyrics, and check your monthly recap.",
      "layers.l2Title": "Fast Audio Engine",
      "layers.l2Desc": "Plays high-quality offline files and optional streams smoothly in the background.",
      "layers.dragHint": "Scroll to explore or drag to rotate in 3D",
      "island.title": "Control music without switching windows.",
      "island.body":
        "A tiny black bar sits quietly at the top of your screen. Hover to skip, scrub, or like a song, and it stays completely out of the way during fullscreen videos and games.",
      "island.s0": "Hidden Line",
      "island.s1": "Mini Bar",
      "island.s2": "Full Controls",
      "island.note0":
        "Hidden line: tucked neatly at the top edge of your screen. Stays out of games and opens when you hover or click.",
      "island.note1":
        "Mini bar: shows album art, song title, and a live moving sound wave while you work.",
      "island.note2":
        "Full controls: scrub the timeline, adjust volume on hover, skip tracks, or like songs in one click.",
      "island.cap0": "Tucked neatly at the top edge of your screen",
      "island.cap1": "Mini Bar: album art, song title, and live sound wave",
      "island.cap2": "Full Controls: timeline, playback buttons, volume, and Like",
      "gallery.title": "Everything you need for daily listening.",
      "gallery.body":
        "Designed around how you actually listen, whether you play offline files or stream your favorites.",
      "gallery.p1Title": "Live Lyrics, Romaji & Translation",
      "gallery.p1Desc":
        "Follow lyrics word by word, nudge the timing if a song is off-beat, and read Romaji or Indonesian and English translations right on screen.",
      "gallery.p2Title": "Your Monthly Listening Recap",
      "gallery.p2Desc":
        "See your listening hours, most-played tracks, and favorite artists every month, kept privately on your own PC with no account needed.",
      "gallery.p3Title": "High-Quality Offline Library",
      "gallery.p3Desc":
        "Add your music folders to play FLAC, WAV, MP3, M4A, and OGG offline, complete with album art and a slide-out lyrics panel.",
      "gallery.p4Title": "Simple, Flexible Settings",
      "gallery.p4Desc":
        "Customize the floating bar, connect Discord status, import Spotify playlists, or turn on lighter visuals for older laptops.",
      "features.title": "Small details that feel right.",
      "features.body": "Fast to open, easy on your memory and battery, and built to stay out of your way.",
      "features.f1Title": "Offline & Streaming Ready",
      "features.f1Desc":
        "Play your own high-quality music files offline, or optionally enable YouTube Music and personal music servers in Settings.",
      "features.f2Title": "Works with Keyboard & Bluetooth",
      "features.f2Desc":
        "Control playback with keyboard media keys, Bluetooth headsets, the Windows lock screen, or global shortcuts while minimized.",
      "features.f3Title": "Stays Light in the Background",
      "features.f3Desc":
        "Minimizing to the system tray puts the interface to sleep so Muse uses minimal memory while your music keeps playing.",
      "features.f4Title": "Smarter Search & Recommendations",
      "features.f4Desc":
        "Puts original studio tracks above random covers or sped-up reuploads, and gently adapts to the songs you like or skip.",
      "features.f5Title": "Import Spotify Playlists",
      "features.f5Desc":
        "Paste any public Spotify playlist link in Settings to recreate your playlist inside Muse in seconds.",
      "features.f6Title": "Private & Discord Ready",
      "features.f6Desc":
        "Show your current song on Discord automatically. Zero ads, zero tracking, and your data never leaves your PC.",
      "closing.title": "Ready for your Windows PC.",
      "closing.body":
        "Muse v0.1.1 is completely free and open source. Visit the GitHub repo, leave a star if you like it, and grab the one-click Windows installer from Releases.",
      "closing.ctaPrimary": "Star & Get on GitHub",
      "closing.ctaSecondary": "View Releases",
      "footer.repo": "Repository",
      "footer.notices": "Third-Party Notices",
      "footer.tech": "Under the hood: built with Rust, Tauri 2, Svelte 5, native Win32, and local SQLite.",
      "footer.disclaimer":
        "Optional YouTube Music playback is off by default and never downloads copyrighted audio. Muse is an independent open-source project and is not affiliated with Google, YouTube, Spotify, Navidrome, Jellyfin, or Discord.",
    },
    id: {
      "page.title": "Muse: Pemutar Musik Windows yang Ringan & Cepat",
      "ch.overview": "Beranda",
      "ch.how": "Cara Kerja",
      "ch.island": "Dynamic Island",
      "ch.gallery": "Tampilan",
      "ch.features": "Fitur",
      "ch.github": "GitHub",
      "nav.how": "Cara Kerja",
      "nav.island": "Dynamic Island",
      "nav.gallery": "Tampilan",
      "nav.features": "Fitur",
      "nav.releases": "Rilis",
      "hero.title": "Musik jernih, tanpa bikin berat.",
      "hero.lead": "Pemutar musik Windows ringan dengan lirik berjalan dan bar mengambang.",
      "hero.ctaPrimary": "Ambil Muse di GitHub",
      "hero.ctaSecondary": "Lihat Rilis",
      "hero.meta": "Gratis untuk Windows 10 & 11, installer sekali klik, open source",
      "hero.tabFilm": "Tonton Video",
      "hero.tabLive": "Tampilan Asli",
      "hero.captionDesktop": "Tangkapan asli Windows 11. Klik pin mana saja untuk melihat fiturnya.",
      "hero.captionMobile": "Tangkapan asli Windows 11 menampilkan rekap bulanan dan kontrol lagu.",
      "film.play": "Putar",
      "film.pause": "Jeda",
      "film.soundOff": "Suara Mati",
      "film.soundOn": "Suara Nyala",
      "film.fullscreen": "Layar Penuh",
      "hotspot.island": "Dynamic Island",
      "hotspot.stats": "Rekap Bulanan",
      "hotspot.lyrics": "Lirik Berjalan",
      "hotspot.engine": "Hemat RAM",
      "layers.title": "Dirancang supaya tetap ringan.",
      "layers.body":
        "Musik tetap jalan mulus meski jendela ditutup ke system tray. Tanpa lag, hemat RAM, dan tidak mengganggu kerjaan atau game.",
      "layers.l0Title": "Kontrol Mengambang",
      "layers.l0Desc": "Selalu siap di tepi atas layar tanpa bikin laptop atau PC melambat.",
      "layers.l1Title": "Tampilan Kaca yang Rapi",
      "layers.l1Desc": "Jelajahi lagu, ikuti lirik per kata, dan cek rekap bulanan dengan nyaman.",
      "layers.l2Title": "Mesin Audio Cepat",
      "layers.l2Desc": "Memutar file offline kualitas tinggi maupun streaming opsional dengan mulus.",
      "layers.dragHint": "Scroll untuk membedah atau geser untuk memutar 3D",
      "island.title": "Atur musik tanpa pindah jendela.",
      "island.body":
        "Bar kecil berwarna hitam pekat hadir tenang di tepi atas layar. Arahkan kursor untuk ganti lagu, geser durasi, atau klik suka, dan otomatis menyingkir saat nonton atau main game fullscreen.",
      "island.s0": "Garis Tipis",
      "island.s1": "Bar Mini",
      "island.s2": "Kontrol Penuh",
      "island.note0":
        "Garis tipis: bersembunyi rapi di tepi atas layar. Tidak mengganggu game dan langsung terbuka saat diarahkan kursor atau diklik.",
      "island.note1":
        "Bar mini: menampilkan sampul album, judul lagu, dan gelombang suara bergerak selagi kamu beraktivitas.",
      "island.note2":
        "Kontrol penuh: geser durasi lagu, atur volume, pindah lagu, atau klik suka langsung dalam sekali klik.",
      "island.cap0": "Terselip rapi di tepi atas layar",
      "island.cap1": "Bar Mini: sampul album, judul lagu, dan gelombang suara",
      "island.cap2": "Kontrol Penuh: durasi, tombol putar, volume, dan Suka",
      "gallery.title": "Semua yang kamu butuh tiap hari.",
      "gallery.body":
        "Dibuat mengikuti cara kamu benar-benar mendengarkan musik, baik file offline di PC maupun streaming favorit.",
      "gallery.p1Title": "Lirik Berjalan, Romaji & Terjemahan",
      "gallery.p1Desc":
        "Ikuti lirik yang menyala kata demi kata, geser timing jika sedikit meleset, dan baca Romaji atau terjemahan Indonesia/Inggris langsung di layar.",
      "gallery.p2Title": "Rekap Musik Bulanan Privat",
      "gallery.p2Desc":
        "Lihat total jam dengar, lagu paling sering diputar, dan artis favoritmu tiap bulan, tersimpan aman di PC sendiri tanpa perlu login.",
      "gallery.p3Title": "Koleksi Musik Offline Kualitas Tinggi",
      "gallery.p3Desc":
        "Tambahkan folder musikmu untuk memutar FLAC, WAV, MP3, M4A, dan OGG tanpa internet, lengkap dengan sampul album dan panel lirik samping.",
      "gallery.p4Title": "Pengaturan Simpel & Fleksibel",
      "gallery.p4Desc":
        "Atur perilaku Dynamic Island, sambungkan status Discord, impor playlist Spotify, atau aktifkan mode ringan untuk laptop lama.",
      "features.title": "Detail kecil yang bikin makin betah.",
      "features.body": "Cepat dibuka, ramah RAM dan baterai, serta dirancang supaya nyaman dipakai seharian.",
      "features.f1Title": "Bisa Offline Maupun Streaming",
      "features.f1Desc":
        "Putar koleksi file musik lokal kualitas tinggi tanpa internet, atau aktifkan YouTube Music & server musik pribadi secara opsional di Pengaturan.",
      "features.f2Title": "Cocok dengan Keyboard & Bluetooth",
      "features.f2Desc":
        "Atur lagu lewat tombol media keyboard, headset Bluetooth, layar kunci Windows, atau pintasan tombol meski jendela sedang diminimize.",
      "features.f3Title": "Tetap Hemat RAM di Background",
      "features.f3Desc":
        "Menutup jendela ke tray akan mengistirahatkan tampilan layar sehingga pemakaian RAM jauh lebih irit sementara musik tetap jalan.",
      "features.f4Title": "Pencarian Pintar & Lebih Akurat",
      "features.f4Desc":
        "Mengutamakan lagu asli studio di hasil teratas (bukan cover acak atau versi sped-up), dan menyesuaikan rekomendasi dari lagu yang kamu suka.",
      "features.f5Title": "Impor Playlist dari Spotify",
      "features.f5Desc":
        "Cukup tempel tautan playlist publik Spotify di Pengaturan untuk memindahkan daftar lagumu ke Muse dalam hitungan detik.",
      "features.f6Title": "Privat & Terhubung ke Discord",
      "features.f6Desc":
        "Tampilkan lagu yang sedang diputar di status Discord secara otomatis. Tanpa iklan, tanpa pelacakan, dan data tetap di PC-mu.",
      "closing.title": "Siap dipasang di PC Windows kamu.",
      "closing.body":
        "Muse v0.1.1 sepenuhnya gratis dan open source. Kunjungi halaman GitHub-nya, kasih star kalau kamu suka, lalu unduh installer Windows sekali klik dari halaman Rilis.",
      "closing.ctaPrimary": "Star & Ambil di GitHub",
      "closing.ctaSecondary": "Lihat Rilis",
      "footer.repo": "Repositori",
      "footer.notices": "Atribusi Pihak Ketiga",
      "footer.tech": "Di balik layar: dibangun dengan Rust, Tauri 2, Svelte 5, Win32 native, dan SQLite lokal.",
      "footer.disclaimer":
        "Integrasi YouTube Music bersifat opsional, mati secara bawaan, dan tidak pernah mengunduh audio berhak cipta. Muse adalah proyek open-source independen dan tidak berafiliasi dengan Google, YouTube, Spotify, Navidrome, Jellyfin, atau Discord.",
    },
  };

  const LANG_STORAGE_KEY = "muse.web.lang";
  let currentLang = "en";
  try {
    const saved = window.localStorage.getItem(LANG_STORAGE_KEY);
    if (saved === "en" || saved === "id") {
      currentLang = saved;
    }
  } catch {}

  const t = (key) => (I18N[currentLang] && I18N[currentLang][key]) || I18N.en[key] || "";

  // --- Utility: Screen-Reader-Safe Split-Word Kinetic Masking ---
  const splitHeadingWords = (el) => {
    if (!el) return [];
    const raw = (el.getAttribute("aria-label") || el.textContent || "").trim();
    if (el.dataset.splitDone === "true" && el.dataset.splitText === raw) {
      return Array.from(el.querySelectorAll(".word-inner"));
    }
    if (!raw) return [];
    el.setAttribute("aria-label", raw);
    el.dataset.splitDone = "true";
    el.dataset.splitText = raw;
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
  let currentChapterKey = "ch.overview";
  let currentChapter = t(currentChapterKey);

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

  const setChapterLabel = (chapterKey, force = false) => {
    if (!islandChapterLabel || !chapterKey) return;
    currentChapterKey = chapterKey;
    const nextLabel = t(chapterKey);
    if (!nextLabel || (!force && nextLabel === currentChapter)) return;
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
      easing: (tVal) => Math.min(1, 1.001 - Math.pow(2, -10 * tVal)),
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

  let teardownPinTrigger = null;
  let islandPinTrigger = null;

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

  // --- Hero Dual Stage Tabs (Watch Preview vs Live App Screen) ---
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

  const syncFilmUI = () => {
    if (!filmVideo) return;
    if (filmPlayBtn) filmPlayBtn.textContent = filmVideo.paused ? t("film.play") : t("film.pause");
    if (filmMuteBtn) {
      filmMuteBtn.textContent = filmVideo.muted ? t("film.soundOff") : t("film.soundOn");
      filmMuteBtn.classList.toggle("is-on", !filmVideo.muted);
    }
  };

  if (filmVideo) {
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

  // --- Section 2: 3-Layer Exploded Stack ---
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

  // --- Section 3: Floating Dynamic Island State Morph ---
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

  const islandNoteFor = (idx) => t(`island.note${idx}`) || t("island.note0");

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
    const nextNote = islandNoteFor(idx);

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

  // --- Bilingual Switcher Engine (EN <-> ID) ---
  const langBtns = Array.from(document.querySelectorAll(".lang-btn"));

  const applyLanguage = (lang, fromUser = false) => {
    if (lang !== "en" && lang !== "id") return;
    currentLang = lang;
    document.documentElement.lang = lang;
    document.title = t("page.title");

    if (fromUser) {
      try {
        window.localStorage.setItem(LANG_STORAGE_KEY, lang);
      } catch {}
    }

    langBtns.forEach((btn) => {
      const on = btn.getAttribute("data-lang") === lang;
      btn.classList.toggle("is-active", on);
      btn.setAttribute("aria-pressed", String(on));
    });

    document.querySelectorAll("[data-i18n]").forEach((el) => {
      const key = el.getAttribute("data-i18n");
      if (!key) return;
      const val = t(key);
      if (!val) return;
      const isHeading = el.tagName === "H1" || el.tagName === "H2";
      if (isHeading) {
        el.removeAttribute("data-split-done");
        el.removeAttribute("data-split-text");
        el.setAttribute("aria-label", val);
        el.textContent = val;
        if (fromUser && hasGsap && !prefersReduced()) {
          const words = splitHeadingWords(el);
          gsap.fromTo(
            words,
            { yPercent: 40, opacity: 0 },
            { yPercent: 0, opacity: 1, duration: 0.42, stagger: 0.025, ease: "expo.out", clearProps: "transform,opacity" },
          );
        }
      } else {
        el.textContent = val;
      }
    });

    if (islandNoteEl) islandNoteEl.textContent = islandNoteFor(activeIslandMode);
    syncFilmUI();
    setChapterLabel(currentChapterKey, true);

    if (fromUser && hasGsap) {
      window.requestAnimationFrame(() => ScrollTrigger.refresh());
    }
  };

  langBtns.forEach((btn) => {
    btn.addEventListener("click", () => {
      const lang = btn.getAttribute("data-lang");
      if (lang && lang !== currentLang) applyLanguage(lang, true);
    });
  });

  // Apply initial language before GSAP splits headings
  applyLanguage(currentLang, false);
  setIslandDemoState(0, false);

  // --- GSAP 3.12 + ScrollTrigger Full Reveal & Scroll Choreography ---
  if (hasGsap) {
    const mm = gsap.matchMedia();

    // 1. Full-Motion Choreography (Desktop + Mobile, gated away from prefers-reduced-motion)
    mm.add("(prefers-reduced-motion: no-preference)", () => {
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

      // D. Everyday Benefits Ledger — Distinct Staggered Sweep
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

      // E. Closing Band — Scrubbed Rise + CTA Stagger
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
          .to(stack, { ...layerPoses[1].stack, duration: 0.9 }, 0.4)
          .to(expIsland, { ...layerPoses[1].island, duration: 0.9 }, 0.4)
          .to(expUi, { ...layerPoses[1].ui, duration: 0.9 }, 0.4)
          .to(expCore, { ...layerPoses[1].core, duration: 0.9 }, 0.4)
          .to(stack, { ...layerPoses[2].stack, duration: 0.9 }, 1.4)
          .to(expIsland, { ...layerPoses[2].island, duration: 0.9 }, 1.4)
          .to(expUi, { ...layerPoses[2].ui, duration: 0.9 }, 1.4)
          .to(expCore, { ...layerPoses[2].core, duration: 0.9 }, 1.4);
      }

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
    document.querySelectorAll("[data-chapter-key]").forEach((sec) => {
      const key = sec.getAttribute("data-chapter-key");
      ScrollTrigger.create({
        trigger: sec,
        start: "top 45%",
        end: "bottom 45%",
        refreshPriority: -1,
        onEnter: () => setChapterLabel(key),
        onEnterBack: () => setChapterLabel(key),
      });
    });

    window.addEventListener("load", () => {
      ScrollTrigger.refresh();
    });
  }
})();
