/* ==========================================================================
   JARVIS Web Dashboard — Christmas Crystalline Snow, Garland & Theme Toggle
   Non-blocking, zero-dependency, isolated from WebSocket / Auth / CryptoJS.
   ========================================================================== */
(function () {
  'use strict';

  const STORAGE_KEY = 'jarvis_christmas_theme';
  const MAX_DT = 0.05;
  const BULB_PALETTE = ['gold', 'crimson', 'emerald', 'ice'];
  const CRYSTAL_TINTS = ['#ffffff', '#e8f8ff', '#cdeeff', '#fff4d6'];

  let enabled = true;
  let rafId = null;
  let lastTimestamp = 0;
  let elapsedTime = 0;
  let width = 0;
  let height = 0;
  let dpr = 1;
  let resizeTimer = null;

  let canvas = null;
  let ctx = null;
  let garlandEl = null;
  let toggleBtn = null;
  let particles = [];
  let crystalSprites = [];
  let puffSprite = null;
  let initialized = false;

  const reducedMotionQuery =
    typeof window.matchMedia === 'function'
      ? window.matchMedia('(prefers-reduced-motion: reduce)')
      : null;

  function prefersReducedMotion() {
    return Boolean(reducedMotionQuery && reducedMotionQuery.matches);
  }

  function readSavedPreference() {
    try {
      const saved = window.localStorage.getItem(STORAGE_KEY);
      if (saved === 'off') return false;
      if (saved === 'on') return true;
    } catch (_) {
      // Ignore storage access errors (private mode / sandboxed iframes)
    }
    return true; // Christmas enabled by default
  }

  function savePreference(isOn) {
    try {
      window.localStorage.setItem(STORAGE_KEY, isOn ? 'on' : 'off');
    } catch (_) {
      // Ignore storage write errors
    }
  }

  /* ── 6-FOLD DENDRITIC CRYSTALLINE SNOWFLAKE SPRITE CACHE ────────────────── */
  function buildCrystalSprite(size, variant, tint) {
    const pad = 4;
    const dim = size + pad * 2;
    const off = document.createElement('canvas');
    off.width = dim * 2;
    off.height = dim * 2;
    const c = off.getContext('2d');
    if (!c) return off;

    c.scale(2, 2);
    c.translate(dim / 2, dim / 2);

    const r = size * 0.46;

    // Subtle crystalline frost halo
    const glow = c.createRadialGradient(0, 0, 0, 0, 0, r * 1.15);
    glow.addColorStop(0, 'rgba(232, 248, 255, 0.32)');
    glow.addColorStop(0.55, 'rgba(191, 234, 255, 0.10)');
    glow.addColorStop(1, 'rgba(191, 234, 255, 0)');
    c.fillStyle = glow;
    c.beginPath();
    c.arc(0, 0, r * 1.15, 0, Math.PI * 2);
    c.fill();

    c.strokeStyle = tint;
    c.fillStyle = tint;
    c.lineCap = 'round';
    c.lineJoin = 'round';

    // 6-fold rotational symmetry
    for (let arm = 0; arm < 6; arm++) {
      c.save();
      c.rotate((arm * Math.PI) / 3);

      // Primary radial spine
      c.lineWidth = Math.max(0.9, r * 0.11);
      c.beginPath();
      c.moveTo(0, 0);
      c.lineTo(0, -r);
      c.stroke();

      // Primary dendritic branches
      const b1Pos = variant % 2 === 0 ? 0.44 : 0.38;
      const b1Len = r * (variant === 2 ? 0.34 : 0.38);
      const b1Angle = 0.82; // ~47 deg
      c.lineWidth = Math.max(0.75, r * 0.085);
      c.beginPath();
      c.moveTo(0, -r * b1Pos);
      c.lineTo(-Math.sin(b1Angle) * b1Len, -r * b1Pos - Math.cos(b1Angle) * b1Len);
      c.moveTo(0, -r * b1Pos);
      c.lineTo(Math.sin(b1Angle) * b1Len, -r * b1Pos - Math.cos(b1Angle) * b1Len);
      c.stroke();

      // Secondary outer branches
      const b2Pos = 0.72;
      const b2Len = r * 0.24;
      c.lineWidth = Math.max(0.65, r * 0.072);
      c.beginPath();
      c.moveTo(0, -r * b2Pos);
      c.lineTo(-Math.sin(b1Angle) * b2Len, -r * b2Pos - Math.cos(b1Angle) * b2Len);
      c.moveTo(0, -r * b2Pos);
      c.lineTo(Math.sin(b1Angle) * b2Len, -r * b2Pos - Math.cos(b1Angle) * b2Len);
      c.stroke();

      // Delicate crystalline tip diamond on alternate variants
      if (variant >= 1) {
        const tipR = Math.max(1.1, r * 0.11);
        c.beginPath();
        c.moveTo(0, -r - tipR * 0.5);
        c.lineTo(tipR * 0.55, -r + tipR * 0.4);
        c.lineTo(0, -r + tipR * 1.1);
        c.lineTo(-tipR * 0.55, -r + tipR * 0.4);
        c.closePath();
        c.fill();
      }

      c.restore();
    }

    // Central hexagonal ice core
    const hexR = r * 0.22;
    c.lineWidth = Math.max(0.7, r * 0.075);
    c.beginPath();
    for (let i = 0; i < 6; i++) {
      const a = (i * Math.PI) / 3 - Math.PI / 6;
      const px = Math.cos(a) * hexR;
      const py = Math.sin(a) * hexR;
      if (i === 0) c.moveTo(px, py);
      else c.lineTo(px, py);
    }
    c.closePath();
    c.stroke();

    return off;
  }

  function buildPuffSprite() {
    const dim = 32;
    const off = document.createElement('canvas');
    off.width = dim;
    off.height = dim;
    const c = off.getContext('2d');
    if (!c) return off;
    const half = dim / 2;
    const grad = c.createRadialGradient(half, half, 0, half, half, half);
    grad.addColorStop(0, '#ffffff');
    grad.addColorStop(0.55, 'rgba(225, 246, 255, 0.75)');
    grad.addColorStop(1, 'rgba(205, 238, 255, 0)');
    c.fillStyle = grad;
    c.beginPath();
    c.arc(half, half, half, 0, Math.PI * 2);
    c.fill();
    return off;
  }

  function initCrystalSprites() {
    crystalSprites = [];
    for (let i = 0; i < 6; i++) {
      const tint = CRYSTAL_TINTS[i % CRYSTAL_TINTS.length];
      crystalSprites.push(buildCrystalSprite(26, i % 3, tint));
    }
    puffSprite = buildPuffSprite();
  }

  /* ── MULTI-LAYER SNOW SIMULATION ────────────────────────────────────────── */
  function createParticle(randomY) {
    const roll = Math.random();
    // Layer 0: distant frost (42%), Layer 1: mid snow (36%), Layer 2: crystalline (22%)
    const layer = roll < 0.42 ? 0 : roll < 0.78 ? 1 : 2;

    const p = {
      layer: layer,
      x: Math.random() * (width || window.innerWidth || 800),
      y: randomY
        ? Math.random() * (height || window.innerHeight || 600)
        : -24 - Math.random() * 48,
      r: 1.5,
      vy: 20,
      vxDrift: 0,
      swayAmp: 12,
      swayFreq: 1.0,
      phase: Math.random() * Math.PI * 2,
      alpha: 0.6,
      twinkleSpeed: 1.2 + Math.random() * 1.8,
      rot: Math.random() * Math.PI * 2,
      vRot: (Math.random() - 0.5) * 0.9,
      spriteIdx: Math.floor(Math.random() * crystalSprites.length),
      tint: CRYSTAL_TINTS[Math.floor(Math.random() * CRYSTAL_TINTS.length)],
    };

    if (layer === 0) {
      p.r = 0.9 + Math.random() * 1.1;
      p.vy = 14 + Math.random() * 14;
      p.swayAmp = 6 + Math.random() * 8;
      p.swayFreq = 0.5 + Math.random() * 0.6;
      p.alpha = 0.28 + Math.random() * 0.30;
    } else if (layer === 1) {
      p.r = 1.9 + Math.random() * 1.5;
      p.vy = 28 + Math.random() * 22;
      p.swayAmp = 14 + Math.random() * 14;
      p.swayFreq = 0.8 + Math.random() * 0.8;
      p.alpha = 0.48 + Math.random() * 0.34;
    } else {
      // Layer 2: crisp rotating 6-fold dendritic crystals
      p.r = 6.5 + Math.random() * 6.5; // half-size (13px to 26px diameter)
      p.vy = 36 + Math.random() * 28;
      p.swayAmp = 20 + Math.random() * 18;
      p.swayFreq = 0.65 + Math.random() * 0.7;
      p.alpha = 0.58 + Math.random() * 0.34;
      p.vRot = (Math.random() < 0.5 ? -1 : 1) * (0.35 + Math.random() * 0.75);
    }

    return p;
  }

  function targetParticleCount() {
    const area = Math.max(1, width * height);
    return Math.max(44, Math.min(110, Math.round(area / 14500)));
  }

  function syncParticles() {
    const target = targetParticleCount();
    while (particles.length < target) {
      particles.push(createParticle(true));
    }
    if (particles.length > target) {
      particles.length = target;
    }
  }

  function stepSnow(dt) {
    if (width <= 0 || height <= 0) return;
    elapsedTime += dt;
    // Gentle organic wind gust oscillation
    const globalWind =
      Math.sin(elapsedTime * 0.42) * 16 +
      Math.sin(elapsedTime * 1.07 + 1.3) * 6;

    const margin = 32;

    for (let i = 0; i < particles.length; i++) {
      const p = particles[i];
      const windScale = p.layer === 0 ? 0.35 : p.layer === 1 ? 0.7 : 1.05;
      const sway = Math.sin(elapsedTime * p.swayFreq + p.phase) * p.swayAmp;

      p.x += (globalWind * windScale + sway) * dt;
      p.y += p.vy * dt;

      if (p.layer === 2) {
        p.rot += p.vRot * dt;
      }

      // Seamless horizontal wrapping
      if (p.x < -margin) p.x = width + margin;
      else if (p.x > width + margin) p.x = -margin;

      // Seamless vertical recycling
      if (p.y > height + margin) {
        p.y = -margin - Math.random() * 24;
        p.x = Math.random() * width;
      }
    }
  }

  function renderSnow() {
    if (!ctx || width <= 0 || height <= 0) return;
    ctx.clearRect(0, 0, width, height);

    for (let i = 0; i < particles.length; i++) {
      const p = particles[i];
      const sparkle =
        0.82 + 0.18 * Math.sin(elapsedTime * p.twinkleSpeed + p.phase);
      const alpha = p.alpha * sparkle;

      if (p.layer === 2 && crystalSprites.length > 0) {
        const sprite = crystalSprites[p.spriteIdx % crystalSprites.length];
        const drawSize = p.r * 2.2;
        ctx.save();
        ctx.globalAlpha = alpha;
        ctx.translate(p.x, p.y);
        ctx.rotate(p.rot);
        ctx.drawImage(sprite, -drawSize / 2, -drawSize / 2, drawSize, drawSize);
        ctx.restore();
      } else if (p.layer === 1 && puffSprite) {
        // Soft frosted mid-layer snow puff (pre-rendered sprite, zero per-frame gradient alloc)
        const sz = p.r * 3.6;
        ctx.globalAlpha = alpha;
        ctx.drawImage(puffSprite, p.x - sz * 0.5, p.y - sz * 0.5, sz, sz);
      } else {
        // Crisp distant snow mote
        ctx.globalAlpha = alpha;
        ctx.fillStyle = p.tint;
        ctx.beginPath();
        ctx.arc(p.x, p.y, p.r, 0, Math.PI * 2);
        ctx.fill();
      }
    }

    ctx.globalAlpha = 1;
  }

  function frame(now) {
    if (!enabled || document.hidden || prefersReducedMotion()) {
      rafId = null;
      return;
    }

    if (!lastTimestamp) {
      lastTimestamp = now;
    }
    const rawDt = (now - lastTimestamp) / 1000;
    lastTimestamp = now;
    const dt = Math.min(Math.max(rawDt, 0), MAX_DT);

    stepSnow(dt);
    renderSnow();

    rafId = window.requestAnimationFrame(frame);
  }

  function startLoop() {
    if (!enabled || document.hidden || !canvas) return;
    if (prefersReducedMotion()) {
      // Draw a single serene static wintry frame without continuous motion
      renderSnow();
      return;
    }
    if (rafId !== null) return;
    lastTimestamp = 0;
    rafId = window.requestAnimationFrame(frame);
  }

  function stopLoop(clearCanvas) {
    if (rafId !== null) {
      window.cancelAnimationFrame(rafId);
      rafId = null;
    }
    lastTimestamp = 0;
    if (clearCanvas && ctx) {
      ctx.clearRect(0, 0, width, height);
    }
  }

  function resizeCanvas() {
    if (!canvas || !ctx) return;
    width = window.innerWidth;
    height = window.innerHeight;
    dpr = Math.min(window.devicePixelRatio || 1, 2);

    canvas.width = Math.max(1, Math.floor(width * dpr));
    canvas.height = Math.max(1, Math.floor(height * dpr));
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    syncParticles();
    // Redistribute out-of-bounds particles smoothly if viewport shrank
    for (let i = 0; i < particles.length; i++) {
      const p = particles[i];
      if (p.x > width + 32) p.x = Math.random() * width;
      if (p.y > height + 32) p.y = Math.random() * height;
    }
    if (enabled) {
      renderSnow();
    }
  }

  function createSnowCanvas() {
    if (document.getElementById('xmas-snow-canvas')) {
      canvas = document.getElementById('xmas-snow-canvas');
    } else {
      canvas = document.createElement('canvas');
      canvas.id = 'xmas-snow-canvas';
      canvas.setAttribute('aria-hidden', 'true');
      document.body.appendChild(canvas);
    }
    ctx = canvas.getContext('2d');
    initCrystalSprites();
    resizeCanvas();
  }

  /* ── TWINKLING FAIRY-LIGHT GARLAND BAR ──────────────────────────────────── */
  function populateGarland() {
    if (!garlandEl) return;
    const w = Math.max(320, window.innerWidth);
    const scallops = Math.max(3, Math.round(w / 220));
    const segW = w / scallops;

    // Build draped evergreen wire SVG + tiny holly accents at scallop joins
    let wirePath = `M 0 3`;
    let hollySvg = '';
    for (let s = 0; s < scallops; s++) {
      const x1 = s * segW;
      const xMid = x1 + segW * 0.5;
      const x2 = (s + 1) * segW;
      wirePath += ` Q ${xMid.toFixed(1)} 17, ${x2.toFixed(1)} 3`;

      if (s > 0) {
        const hx = x1.toFixed(1);
        hollySvg +=
          `<g transform="translate(${hx}, 4)">` +
          `<ellipse cx="-5" cy="1" rx="5.2" ry="2.3" transform="rotate(-18 -5 1)" fill="#1b6b46" stroke="#2ecc71" stroke-width="0.5"/>` +
          `<ellipse cx="5" cy="1" rx="5.2" ry="2.3" transform="rotate(18 5 1)" fill="#1b6b46" stroke="#2ecc71" stroke-width="0.5"/>` +
          `<circle cx="-1.6" cy="2.6" r="1.7" fill="#e63946"/>` +
          `<circle cx="1.6" cy="2.6" r="1.7" fill="#ff4d5a"/>` +
          `<circle cx="0" cy="0.7" r="1.6" fill="#ffd166" opacity="0.88"/>` +
          `</g>`;
      }
    }

    const svgHtml =
      `<svg class="xmas-garland-wire" viewBox="0 0 ${w} 26" preserveAspectRatio="none" aria-hidden="true">` +
      `<path d="${wirePath}" fill="none" stroke="rgba(20, 74, 52, 0.92)" stroke-width="2.2" stroke-linecap="round"/>` +
      `<path d="${wirePath}" fill="none" stroke="rgba(255, 209, 102, 0.28)" stroke-width="0.8" stroke-dasharray="4 6"/>` +
      hollySvg +
      `</svg>`;

    // Compute fairy-light bulb positions along the quadratic scallop curve
    const bulbsPerScallop = w < 520 ? 3 : 4;
    const totalBulbs = scallops * bulbsPerScallop;
    const frag = document.createDocumentFragment();

    for (let i = 0; i < totalBulbs; i++) {
      const s = Math.floor(i / bulbsPerScallop);
      const localIdx = i % bulbsPerScallop;
      const t = (localIdx + 0.5) / bulbsPerScallop; // 0..1 within scallop
      const x = s * segW + t * segW;
      // Quadratic Bezier y(t) for P0=3, P1=17, P2=3: 3 + 28*t*(1-t)
      const y = 3 + 28 * t * (1 - t);

      const bulb = document.createElement('span');
      const color = BULB_PALETTE[i % BULB_PALETTE.length];
      bulb.className = `xmas-bulb xmas-bulb--${color}`;
      bulb.style.left = `${(x / w) * 100}%`;
      bulb.style.top = `${(y + 2).toFixed(1)}px`;
      // Deterministic organic phase staggering
      const delay = ((i * 0.47) % 2.9).toFixed(2);
      const dur = (2.3 + ((i * 0.37) % 1.6)).toFixed(2);
      bulb.style.setProperty('--twinkle-delay', `${delay}s`);
      bulb.style.setProperty('--twinkle-dur', `${dur}s`);
      frag.appendChild(bulb);
    }

    garlandEl.innerHTML = svgHtml;
    const bulbsWrap = document.createElement('div');
    bulbsWrap.className = 'xmas-garland-bulbs';
    bulbsWrap.appendChild(frag);
    garlandEl.appendChild(bulbsWrap);
  }

  function createGarland() {
    if (document.getElementById('xmas-garland')) {
      garlandEl = document.getElementById('xmas-garland');
    } else {
      garlandEl = document.createElement('div');
      garlandEl.id = 'xmas-garland';
      garlandEl.className = 'xmas-garland';
      garlandEl.setAttribute('aria-hidden', 'true');

      const header = document.querySelector('header');
      if (header && header.parentNode) {
        header.parentNode.insertBefore(garlandEl, header);
      } else {
        garlandEl.classList.add('xmas-garland--fixed');
        document.body.insertBefore(garlandEl, document.body.firstChild);
      }
    }
    populateGarland();
  }

  /* ── HEADER CHRISTMAS THEME TOGGLE BUTTON ───────────────────────────────── */
  function updateToggleButton() {
    if (!toggleBtn) return;
    toggleBtn.setAttribute('aria-pressed', enabled ? 'true' : 'false');
    toggleBtn.title = enabled
      ? 'Christmas theme: ON (click for Classic)'
      : 'Christmas theme: OFF (click for Christmas)';
  }

  function createToggleButton() {
    if (document.getElementById('xmas-toggle')) {
      toggleBtn = document.getElementById('xmas-toggle');
    } else {
      toggleBtn = document.createElement('button');
      toggleBtn.id = 'xmas-toggle';
      toggleBtn.type = 'button';
      toggleBtn.className = 'xmas-toggle';
      toggleBtn.setAttribute('aria-label', 'Toggle Christmas theme');
      toggleBtn.innerHTML = '<span class="xmas-toggle-icon" aria-hidden="true">❄</span>';

      const header = document.querySelector('header');
      if (header) {
        header.appendChild(toggleBtn);
      } else {
        toggleBtn.classList.add('xmas-toggle--floating');
        document.body.appendChild(toggleBtn);
      }

      toggleBtn.addEventListener('click', function () {
        setEnabled(!enabled);
      });
    }
    updateToggleButton();
  }

  /* ── THEME STATE CONTROL ────────────────────────────────────────────────── */
  function markExistingSettled() {
    const els = document.querySelectorAll('.msg, .msg-file, .card');
    for (let i = 0; i < els.length; i++) {
      els[i].setAttribute('data-xmas-settled', '1');
    }
  }

  function emitThemeChange() {
    try {
      window.dispatchEvent(
        new CustomEvent('jarvis:christmas-change', { detail: { enabled: enabled } })
      );
    } catch (_) {
      // Ignore CustomEvent issues in legacy environments
    }
  }

  function applyThemeState() {
    if (!document.body) return;
    if (document.documentElement) {
      document.documentElement.classList.toggle('christmas-off', !enabled);
    }
    document.body.classList.toggle('christmas-off', !enabled);
    updateToggleButton();

    if (enabled) {
      startLoop();
    } else {
      stopLoop(true);
    }
  }

  function setEnabled(nextState) {
    const prev = enabled;
    enabled = Boolean(nextState);
    if (initialized && prev !== enabled) {
      // Prevent already-rendered feed messages & login card from replaying entrance animations
      markExistingSettled();
    }
    savePreference(enabled);
    applyThemeState();
    if (prev !== enabled) {
      emitThemeChange();
    }
    return enabled;
  }

  function toggle() {
    return setEnabled(!enabled);
  }

  function isEnabled() {
    return enabled;
  }

  /* ── EVENT LISTENERS ────────────────────────────────────────────────────── */
  function onVisibilityChange() {
    if (document.hidden) {
      stopLoop(false);
    } else if (enabled) {
      startLoop();
    }
  }

  function onResize() {
    if (resizeTimer) window.clearTimeout(resizeTimer);
    resizeTimer = window.setTimeout(function () {
      resizeTimer = null;
      resizeCanvas();
      populateGarland();
    }, 90);
  }

  function onReducedMotionChange() {
    if (!enabled) return;
    if (prefersReducedMotion()) {
      stopLoop(false);
      renderSnow();
    } else {
      startLoop();
    }
  }

  function onStorage(e) {
    if (!e || e.key !== STORAGE_KEY) return;
    const next = e.newValue !== 'off';
    if (next === enabled) return;
    markExistingSettled();
    enabled = next;
    applyThemeState();
    emitThemeChange();
  }

  function destroy() {
    stopLoop(true);
    if (resizeTimer) {
      window.clearTimeout(resizeTimer);
      resizeTimer = null;
    }
    document.removeEventListener('visibilitychange', onVisibilityChange);
    window.removeEventListener('resize', onResize);
    window.removeEventListener('storage', onStorage);
    if (reducedMotionQuery) {
      if (typeof reducedMotionQuery.removeEventListener === 'function') {
        reducedMotionQuery.removeEventListener('change', onReducedMotionChange);
      } else if (typeof reducedMotionQuery.removeListener === 'function') {
        reducedMotionQuery.removeListener(onReducedMotionChange);
      }
    }
    if (canvas && canvas.parentNode) canvas.parentNode.removeChild(canvas);
    if (garlandEl && garlandEl.parentNode) garlandEl.parentNode.removeChild(garlandEl);
    if (toggleBtn && toggleBtn.parentNode) toggleBtn.parentNode.removeChild(toggleBtn);
    canvas = null;
    ctx = null;
    garlandEl = null;
    toggleBtn = null;
    puffSprite = null;
    crystalSprites = [];
    initialized = false;
  }

  /* ── BOOTSTRAP ──────────────────────────────────────────────────────────── */
  function init() {
    enabled = readSavedPreference();
    if (document.documentElement) {
      document.documentElement.classList.toggle('christmas-off', !enabled);
    }
    document.body.classList.toggle('christmas-off', !enabled);

    // Once the login card entrance (or early invalid-PIN shake) finishes, mark settled
    const loginCard = document.querySelector('.card');
    if (loginCard) {
      loginCard.addEventListener('animationend', function (ev) {
        if (ev.animationName === 'xmas-card-float' || ev.animationName === 'shake') {
          loginCard.setAttribute('data-xmas-settled', '1');
        }
      });
    }

    createGarland();
    createToggleButton();
    createSnowCanvas();

    document.addEventListener('visibilitychange', onVisibilityChange);
    window.addEventListener('resize', onResize, { passive: true });
    window.addEventListener('storage', onStorage);
    if (reducedMotionQuery) {
      if (typeof reducedMotionQuery.addEventListener === 'function') {
        reducedMotionQuery.addEventListener('change', onReducedMotionChange);
      } else if (typeof reducedMotionQuery.addListener === 'function') {
        reducedMotionQuery.addListener(onReducedMotionChange);
      }
    }

    applyThemeState();
    initialized = true;
  }

  window.JarvisChristmas = {
    isEnabled: isEnabled,
    setEnabled: setEnabled,
    toggle: toggle,
    destroy: destroy,
  };

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', init, { once: true });
  } else {
    init();
  }
})();
