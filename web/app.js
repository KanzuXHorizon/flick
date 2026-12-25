(() => {
  // 1. Subtle ambient particle grid in hero
  const canvas = document.getElementById("hero-canvas");
  if (canvas && !window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
    const ctx = canvas.getContext("2d");
    let w = 0, h = 0, pts = [];
    const resize = () => {
      w = canvas.width = canvas.offsetWidth * devicePixelRatio;
      h = canvas.height = canvas.offsetHeight * devicePixelRatio;
      pts = Array.from({ length: 34 }, () => ({
        x: Math.random() * w,
        y: Math.random() * h,
        vx: (Math.random() - 0.5) * 0.25 * devicePixelRatio,
        vy: (Math.random() - 0.5) * 0.25 * devicePixelRatio,
        r: (Math.random() * 1.6 + 0.8) * devicePixelRatio,
      }));
    };
    const tick = () => {
      ctx.clearRect(0, 0, w, h);
      for (const p of pts) {
        p.x += p.vx; p.y += p.vy;
        if (p.x < 0 || p.x > w) p.vx *= -1;
        if (p.y < 0 || p.y > h) p.vy *= -1;
        ctx.fillStyle = "rgba(199, 239, 153, 0.28)";
        ctx.beginPath();
        ctx.arc(p.x, p.y, p.r, 0, Math.PI * 2);
        ctx.fill();
      }
      requestAnimationFrame(tick);
    };
    resize();
    window.addEventListener("resize", resize);
    tick();
  }

  // 2. Interactive Live HUD Studio
  const hudSim = document.getElementById("hud-sim");
  const stage = document.getElementById("studio-stage");
  const opacitySlider = document.getElementById("opacity-slider");
  const opacityVal = document.getElementById("opacity-val");

  const state = {
    layout: "inline-sig",
    opacity: 78,
    metrics: new Set(["fps", "low", "ft", "gpu", "temp", "cpu", "ram"]),
    data: { fps: 144, low: 112, ft: 6.9, gpu: 96, temp: 68, cpu: 23, ram: 9.7, vram: 4.8 },
  };

  function syncMetricChips() {
    document.querySelectorAll("#metric-pills .chip").forEach((b) => {
      b.classList.toggle("active", state.metrics.has(b.dataset.metric));
    });
  }

  function bgStyle() {
    const a = (state.opacity / 100).toFixed(2);
    return `background: rgba(18, 20, 23, ${a}); border: 1px solid rgba(255, 255, 255, ${(state.opacity * 0.0012).toFixed(3)});`;
  }

  function renderHud() {
    const d = state.data;
    const m = state.metrics;
    const isSig = state.layout === "inline-sig";

    if (state.layout === "inline-sig" || state.layout === "inline-full") {
      const groups = [];
      let g0 = "";
      if (m.has("fps")) g0 += isSig ? `<span class="fps-lime">${d.fps} FPS</span>` : `<span class="lbl">FPS</span><span class="val">${d.fps}</span>`;
      if (m.has("low")) g0 += `${g0 ? '<span class="gap"></span>' : ""}<span class="lbl">1% Low</span><span class="val">${d.low}</span>`;
      if (m.has("ft")) g0 += `${g0 ? '<span class="gap"></span>' : ""}<span class="val">${d.ft.toFixed(1)} ms</span>`;
      if (g0) groups.push(g0);

      let g1 = "";
      if (m.has("gpu")) g1 += `<span class="lbl">GPU</span><span class="val">${d.gpu}%</span>`;
      if (m.has("temp")) g1 += `${g1 ? '<span class="gap"></span>' : '<span class="lbl">GPU</span>'}<span class="val">${d.temp}°C</span>`;
      if (state.layout === "inline-full" && (m.has("gpu") || m.has("temp"))) g1 += `<span class="gap"></span><span class="lbl">2370 MHz</span><span class="gap"></span><span class="lbl">72 W</span>`;
      if (g1) groups.push(g1);

      if (m.has("cpu")) groups.push(`<span class="lbl">CPU</span><span class="val">${d.cpu}%</span>`);
      if (m.has("ram")) groups.push(`<span class="lbl">RAM</span><span class="val">${d.ram.toFixed(1)} GB</span>`);
      if (m.has("vram")) groups.push(`<span class="lbl">VRAM</span><span class="val">${d.vram.toFixed(1)} GB</span>`);

      hudSim.className = "hud-sim hud-inline";
      hudSim.setAttribute("style", bgStyle());
      hudSim.innerHTML = groups.length ? groups.join('<span class="hsep"></span>') : `<span class="lbl">FLICK --</span>`;
      return;
    }

    if (state.layout === "minimal") {
      hudSim.className = "hud-sim hud-card";
      hudSim.setAttribute("style", bgStyle());
      hudSim.innerHTML = `
        <div class="hud-card-col"><span class="big">${d.fps}</span><span class="k">FPS</span></div>
        <div class="hud-card-col"><span class="mid">${d.ft.toFixed(1)} ms</span><span class="k">Frametime</span></div>
      `;
      return;
    }

    if (state.layout === "compact") {
      const cols = [];
      if (m.has("fps")) cols.push(`<div class="hud-card-col"><span class="big">${d.fps}</span><span class="k">FPS</span></div>`);
      if (m.has("low")) cols.push(`<div class="hud-card-col"><span class="mid">${d.low}</span><span class="k">1% Low</span></div>`);
      if (m.has("gpu")) cols.push(`<div class="hud-card-col"><span class="mid">${d.gpu}%</span><span class="k">GPU</span></div>`);
      if (m.has("temp")) cols.push(`<div class="hud-card-col"><span class="mid">${d.temp}°C</span><span class="k">Temp</span></div>`);
      if (m.has("cpu")) cols.push(`<div class="hud-card-col"><span class="mid">${d.cpu}%</span><span class="k">CPU</span></div>`);
      if (m.has("ram")) cols.push(`<div class="hud-card-col"><span class="mid">${d.ram.toFixed(1)} GB</span><span class="k">RAM</span></div>`);
      if (m.has("vram")) cols.push(`<div class="hud-card-col"><span class="mid">${d.vram.toFixed(1)} GB</span><span class="k">VRAM</span></div>`);
      hudSim.className = "hud-sim hud-card";
      hudSim.setAttribute("style", bgStyle());
      hudSim.innerHTML = cols.join("") || `<span class="k">FLICK --</span>`;
      return;
    }

    // vertical
    const rows = [];
    if (m.has("low")) rows.push(`<div class="v-row"><span>1% Low</span><span>${d.low} FPS</span></div>`);
    if (m.has("ft")) rows.push(`<div class="v-row"><span>Frametime</span><span>${d.ft.toFixed(1)} ms</span></div>`);
    if (m.has("gpu")) rows.push(`<div class="v-row"><span>GPU</span><span>${d.gpu}%</span></div>`);
    if (m.has("temp")) rows.push(`<div class="v-row"><span>GPU Temp</span><span>${d.temp}°C</span></div>`);
    if (m.has("cpu")) rows.push(`<div class="v-row"><span>CPU</span><span>${d.cpu}%</span></div>`);
    if (m.has("ram")) rows.push(`<div class="v-row"><span>RAM</span><span>${d.ram.toFixed(1)} GB</span></div>`);
    if (m.has("vram")) rows.push(`<div class="v-row"><span>VRAM</span><span>${d.vram.toFixed(1)} GB</span></div>`);
    hudSim.className = "hud-sim hud-vertical";
    hudSim.setAttribute("style", bgStyle());
    hudSim.innerHTML = `
      <div class="v-top"><span class="k">FLICK</span><span class="v-fps">${d.fps}</span></div>
      ${rows.join("")}
    `;
  }

  document.querySelectorAll("#layout-pills .pill").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll("#layout-pills .pill").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
      state.layout = btn.dataset.layout;
      if (state.layout === "inline-full") {
        state.metrics = new Set(["fps", "low", "ft", "gpu", "temp", "cpu", "ram", "vram"]);
        syncMetricChips();
      } else if (state.layout === "inline-sig") {
        state.metrics.delete("vram");
        syncMetricChips();
      }
      renderHud();
    });
  });

  document.querySelectorAll("#metric-pills .chip").forEach((btn) => {
    btn.addEventListener("click", () => {
      const key = btn.dataset.metric;
      if (state.metrics.has(key)) state.metrics.delete(key);
      else state.metrics.add(key);
      btn.classList.toggle("active");
      renderHud();
    });
  });

  document.querySelectorAll(".scene-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll(".scene-btn").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
      stage.className = `studio-stage scene-${btn.dataset.scene}`;
    });
  });

  opacitySlider.addEventListener("input", () => {
    state.opacity = Number(opacitySlider.value);
    opacityVal.textContent = `${state.opacity}%`;
    renderHud();
  });

  renderHud();
  setInterval(() => {
    const fps = 138 + Math.round(Math.random() * 11);
    state.data.fps = fps;
    state.data.low = Math.min(fps - 18, 106 + Math.round(Math.random() * 10));
    state.data.ft = 1000 / fps;
    state.data.gpu = 92 + Math.round(Math.random() * 6);
    state.data.cpu = 21 + Math.round(Math.random() * 6);
    renderHud();
  }, 1500);

  // 3. Screenshot Gallery & Lightbox
  const shots = {
    "control-center": { src: "assets/control-center.png", cap: "Control Center — Custom dark Win11 chrome with 6 pages, embedded app icon, and Snap Layouts. Click image to zoom." },
    "inline-sig": { src: "assets/hud-inline-signature.png", cap: "Inline Signature — Single-line transparent HUD with FLICK Lime accent and crisp grayscale AA text." },
    "inline-full": { src: "assets/hud-inline-full.png", cap: "Inline Full — Full telemetry line including GPU clock, power, and VRAM (toggleable in Metrics)." },
    "minimal": { src: "assets/hud-minimal.png", cap: "Minimal — Focused FPS + frametime card with restrained graphite background." },
    "compact": { src: "assets/hud-compact.png", cap: "Compact — Balanced horizontal card for everyday gaming." },
    "vertical": { src: "assets/hud-vertical.png", cap: "Vertical — Detailed vertical diagnostics stack." },
  };
  const gImg = document.getElementById("gallery-img");
  const gCap = document.getElementById("gallery-cap");
  document.querySelectorAll(".gtab").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll(".gtab").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
      const item = shots[btn.dataset.shot];
      gImg.src = item.src;
      gImg.alt = item.cap;
      gCap.textContent = item.cap;
    });
  });

  const lightbox = document.getElementById("lightbox");
  const lbImg = document.getElementById("lightbox-img");
  gImg.addEventListener("click", () => {
    lbImg.src = gImg.src;
    lbImg.alt = gImg.alt;
    lightbox.hidden = false;
  });
  document.getElementById("lightbox-close").addEventListener("click", () => (lightbox.hidden = true));
  lightbox.addEventListener("click", (e) => { if (e.target === lightbox) lightbox.hidden = true; });
  document.addEventListener("keydown", (e) => { if (e.key === "Escape") lightbox.hidden = true; });

  // 4. Copy buttons
  document.querySelectorAll(".copy-btn").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const orig = btn.textContent;
      try {
        await navigator.clipboard.writeText(btn.dataset.copy);
        btn.textContent = "Copied!";
        setTimeout(() => (btn.textContent = orig), 1400);
      } catch {
        btn.textContent = "Select manually";
        setTimeout(() => (btn.textContent = orig), 1600);
      }
    });
  });

  // 5. Scroll reveal + Benchmark bar animation
  const io = new IntersectionObserver(
    (entries) => {
      for (const e of entries) {
        if (e.isIntersecting) {
          e.target.classList.add("in");
          if (e.target.id === "bench-bars") {
            e.target.querySelectorAll(".bench-fill").forEach((bar) => {
              bar.style.width = `${bar.dataset.pct}%`;
            });
          }
          io.unobserve(e.target);
        }
      }
    },
    { threshold: 0.14 }
  );
  document.querySelectorAll(".reveal").forEach((el) => io.observe(el));
})();
