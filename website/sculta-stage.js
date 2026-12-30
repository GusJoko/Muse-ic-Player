import * as THREE from "three";
import { GLTFLoader } from "three/addons/loaders/GLTFLoader.js";
import { RoomEnvironment } from "three/addons/environments/RoomEnvironment.js";

const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
const loader = new GLTFLoader();

function supportsWebGL() {
  try {
    const c = document.createElement("canvas");
    return Boolean(window.WebGLRenderingContext && (c.getContext("webgl2") || c.getContext("webgl")));
  } catch {
    return false;
  }
}

if (supportsWebGL()) {
  const api = {
    readyA: false,
    readyB: false,
    setHeroScroll: () => {},
    setTeardownProgress: () => {},
    setTeardownLayer: () => {},
  };
  window.__museSculta = api;

  function createStudio(container, camPos, fov = 34) {
    const w = container.clientWidth || 320;
    const h = container.clientHeight || 320;
    const renderer = new THREE.WebGLRenderer({
      antialias: true,
      alpha: true,
      powerPreference: "high-performance",
    });
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    renderer.setSize(w, h);
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 1.18;
    renderer.domElement.setAttribute("aria-hidden", "true");
    container.appendChild(renderer.domElement);

    const scene = new THREE.Scene();
    const pmrem = new THREE.PMREMGenerator(renderer);
    scene.environment = pmrem.fromScene(new RoomEnvironment(), 0.04).texture;
    scene.environmentIntensity = 0.85;

    const camera = new THREE.PerspectiveCamera(fov, w / h, 0.01, 40);
    camera.position.set(...camPos);
    camera.lookAt(0, 0, 0);

    const key = new THREE.DirectionalLight(0xdbeeff, 2.4);
    key.position.set(2.4, 3.8, 3.2);
    scene.add(key);

    const rim = new THREE.DirectionalLight(0x38bdf8, 1.5);
    rim.position.set(-3.0, 1.4, -2.6);
    scene.add(rim);

    const fill = new THREE.HemisphereLight(0x7cc4ff, 0x050d17, 0.72);
    scene.add(fill);

    const ro = new ResizeObserver(() => {
      const nw = container.clientWidth;
      const nh = container.clientHeight;
      if (nw > 0 && nh > 0) {
        camera.aspect = nw / nh;
        camera.updateProjectionMatrix();
        renderer.setSize(nw, nh);
        renderer.render(scene, camera);
      }
    });
    ro.observe(container);

    return { renderer, scene, camera };
  }

  // =========================================================================
  // CONCEPT A: Floating 3D Glass & Aluminum Muse Squircle (Hero Emblem)
  // =========================================================================
  const heroMount = document.getElementById("hero-squircle-3d");
  if (heroMount) {
    const studioA = createStudio(heroMount, [0.02, 0.03, 0.205], 32);
    let modelA = null;
    let visibleA = true;
    let ptrX = 0;
    let ptrY = 0;
    let curX = 0;
    let curY = 0;
    let heroScroll = 0;

    if (!reduced) {
      window.addEventListener(
        "pointermove",
        (e) => {
          ptrX = (e.clientX / window.innerWidth - 0.5) * 2;
          ptrY = (e.clientY / window.innerHeight - 0.5) * 2;
        },
        { passive: true },
      );
    }

    const obsA = new IntersectionObserver(
      (entries) => {
        visibleA = entries[0]?.isIntersecting ?? false;
      },
      { threshold: 0.05 },
    );
    obsA.observe(heroMount);

    api.setHeroScroll = (p) => {
      heroScroll = Math.max(0, Math.min(1, p));
      if (reduced && modelA) {
        studioA.renderer.render(studioA.scene, studioA.camera);
      }
    };

    loader.load(
      "./assets/models/muse_squircle.glb",
      (gltf) => {
        modelA = gltf.scene;
        modelA.rotation.x = Math.PI * 0.45;
        modelA.rotation.z = -0.1;
        studioA.scene.add(modelA);
        heroMount.classList.add("is-3d-ready");
        api.readyA = true;
        studioA.renderer.render(studioA.scene, studioA.camera);
      },
      undefined,
      () => {},
    );

    if (!reduced) {
      const tickA = (ts) => {
        if (visibleA && modelA) {
          const sec = ts * 0.001;
          curX += (ptrX - curX) * 0.07;
          curY += (ptrY - curY) * 0.07;
          modelA.position.y = Math.sin(sec * 1.5) * 0.0028;
          modelA.rotation.x = Math.PI * 0.45 + curY * 0.22 - heroScroll * 0.35;
          modelA.rotation.y = Math.sin(sec * 0.7) * 0.14 + curX * 0.32 + heroScroll * 0.65;
          modelA.rotation.z = -0.08 - curX * 0.08;
          studioA.renderer.render(studioA.scene, studioA.camera);
        }
        requestAnimationFrame(tickA);
      };
      requestAnimationFrame(tickA);
    }
  }

  // =========================================================================
  // CONCEPT B: 3D Exploded Hardware Stack (#teardown Architecture)
  // =========================================================================
  const stackMount = document.getElementById("teardown-3d-stage");
  const stackWrapper = document.getElementById("exploded-stage");
  if (stackMount) {
    const studioB = createStudio(stackMount, [0.15, 0.14, 0.235], 34);
    studioB.camera.lookAt(0, 0.012, 0);

    let stackRoot = null;
    let layerNotch = null;
    let layerUi = null;
    let layerCore = null;
    let visibleB = false;

    // Target & smoothed state driven by GSAP ScrollTrigger + subtle pointer drag
    let targetProgress = 0.14;
    let smoothProgress = 0.14;
    let dragYaw = 0;
    let dragPitch = 0;
    let targetDragYaw = 0;
    let targetDragPitch = 0;
    let dragging = false;
    let lastX = 0;
    let lastY = 0;

    stackMount.addEventListener("pointerdown", (e) => {
      if (reduced) return;
      dragging = true;
      lastX = e.clientX;
      lastY = e.clientY;
      stackMount.setPointerCapture(e.pointerId);
    });
    stackMount.addEventListener("pointermove", (e) => {
      if (!dragging) return;
      const dx = e.clientX - lastX;
      const dy = e.clientY - lastY;
      lastX = e.clientX;
      lastY = e.clientY;
      targetDragYaw = Math.max(-0.75, Math.min(0.75, targetDragYaw + dx * 0.006));
      targetDragPitch = Math.max(-0.32, Math.min(0.32, targetDragPitch + dy * 0.005));
    });
    const endDrag = () => {
      dragging = false;
    };
    stackMount.addEventListener("pointerup", endDrag);
    stackMount.addEventListener("pointercancel", endDrag);

    const obsB = new IntersectionObserver(
      (entries) => {
        visibleB = entries[0]?.isIntersecting ?? false;
        if (visibleB && stackRoot && reduced) {
          applyStackPose(targetProgress, 0, 0);
          studioB.renderer.render(studioB.scene, studioB.camera);
        }
      },
      { threshold: 0.05 },
    );
    obsB.observe(stackMount);

    function applyStackPose(p, yawOff, pitchOff) {
      if (!stackRoot || !layerNotch || !layerUi || !layerCore) return;
      const clamped = Math.max(0, Math.min(1, p));

      // Three-beat architectural choreography:
      // 0.00..0.34 -> Focus Win32 Dynamic Island Notch elevated on top
      // 0.34..0.68 -> Pivot cleanly to showcase translucent Svelte 5 Liquid Glass UI slab
      // 0.68..1.00 -> Lift top layers high & orbit toward Rust CNC Core + gold audio jack
      const explode = 0.22 + clamped * 0.65;
      const coreReveal = Math.max(0, (clamped - 0.52) / 0.48);

      layerNotch.position.y = explode * 0.036 + coreReveal * 0.008;
      layerUi.position.y = explode * 0.01 + coreReveal * 0.018;
      layerCore.position.y = -explode * 0.022 - coreReveal * 0.01;

      stackRoot.rotation.y = -0.36 + clamped * 0.92 + yawOff;
      stackRoot.rotation.x = 0.08 - Math.sin(clamped * Math.PI) * 0.14 + coreReveal * 0.16 + pitchOff;

      // Camera gently orbits lower & closer as we inspect the Rust Core at Beat 2
      const camY = 0.145 - Math.sin(clamped * Math.PI) * 0.02 + coreReveal * 0.015;
      const camZ = 0.238 - Math.sin(clamped * Math.PI) * 0.016;
      studioB.camera.position.set(0.145 - clamped * 0.045, camY, camZ);
      studioB.camera.lookAt(0, 0.012 - coreReveal * 0.01, 0);
    }

    api.setTeardownProgress = (p) => {
      targetProgress = Math.max(0, Math.min(1, p));
      if (reduced && stackRoot) {
        applyStackPose(targetProgress, 0, 0);
        studioB.renderer.render(studioB.scene, studioB.camera);
      }
    };

    api.setTeardownLayer = (idx) => {
      const presets = [0.14, 0.5, 0.92];
      targetProgress = presets[idx] ?? 0.14;
      if (reduced && stackRoot) {
        applyStackPose(targetProgress, 0, 0);
        studioB.renderer.render(studioB.scene, studioB.camera);
      }
    };

    loader.load(
      "./assets/models/muse_hardware_stack.glb",
      (gltf) => {
        stackRoot = gltf.scene;
        stackRoot.traverse((obj) => {
          if (obj.name === "layer_notch") layerNotch = obj;
          if (obj.name === "layer_ui") layerUi = obj;
          if (obj.name === "layer_core") layerCore = obj;
        });
        studioB.scene.add(stackRoot);
        applyStackPose(targetProgress, 0, 0);
        if (stackWrapper) stackWrapper.classList.add("is-3d-ready");
        api.readyB = true;
        studioB.renderer.render(studioB.scene, studioB.camera);
      },
      undefined,
      () => {},
    );

    if (!reduced) {
      const tickB = (ts) => {
        if (visibleB && stackRoot) {
          smoothProgress += (targetProgress - smoothProgress) * 0.11;
          if (!dragging) {
            targetDragYaw *= 0.94;
            targetDragPitch *= 0.94;
          }
          dragYaw += (targetDragYaw - dragYaw) * 0.12;
          dragPitch += (targetDragPitch - dragPitch) * 0.12;

          const idleFloat = Math.sin(ts * 0.0012) * 0.0022;
          applyStackPose(smoothProgress, dragYaw, dragPitch);
          stackRoot.position.y = idleFloat;
          studioB.renderer.render(studioB.scene, studioB.camera);
        }
        requestAnimationFrame(tickB);
      };
      requestAnimationFrame(tickB);
    }
  }
}
