// Full-window 3D rain + windowpane droplet engine, ported from the Rainy day
// reference. The overlay is pointer-transparent and clips droplet blooms to the
// real deck key rectangles so drops appear to stick and glide on the keys.

import {
  AfterViewInit,
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  OnDestroy,
  ViewChild,
} from '@angular/core';

interface KeyRect {
  el: HTMLElement;
  isKey: boolean;
  left: number;
  top: number;
  right: number;
  bottom: number;
  width: number;
  height: number;
}

interface RainStreak {
  x: number;
  y: number;
  z: number;
  speed: number;
  len: number;
  alpha: number;
}

interface GlassDrop {
  keyEl: HTMLElement;
  keyBottom: number;
  x: number;
  y: number;
  r: number;
  vy: number;
  vx: number;
  wobble: number;
  sliding: boolean;
  fling: boolean;
}

interface Particle {
  x: number;
  y: number;
  vx: number;
  vy: number;
  r: number;
  alpha: number;
  glossy?: boolean;
  canStick?: boolean;
  targetRect?: KeyRect;
}

const DROP_RGB = '186, 230, 253';
const RAIN_RGB = '147, 197, 253';
const LIGHTNING_RGB = '219, 234, 254';

@Component({
  selector: 'app-rain-overlay',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <div class="rain-overlay" aria-hidden="true">
      <canvas #rainCanvas class="rain-canvas"></canvas>
      <span #lightning class="lightning-flash"></span>
    </div>
  `,
  styles: `
    :host {
      position: fixed;
      inset: 0;
      z-index: 60;
      overflow: hidden;
      pointer-events: none;
      mix-blend-mode: screen;
    }

    .rain-overlay,
    .rain-canvas {
      position: absolute;
      inset: 0;
      width: 100%;
      height: 100%;
    }

    .rain-canvas {
      display: block;
    }

    .lightning-flash {
      position: absolute;
      inset: 0;
      opacity: 0;
      pointer-events: none;
      background: radial-gradient(
        circle at 50% 10%,
        rgba(${LIGHTNING_RGB}, 0.9),
        rgba(${LIGHTNING_RGB}, 0.25) 55%,
        transparent 90%
      );
      mix-blend-mode: screen;
      transition: opacity 0.08s ease-out;
    }
  `,
})
export class RainOverlay implements AfterViewInit, OnDestroy {
  @ViewChild('rainCanvas', { static: true })
  private readonly canvasRef!: ElementRef<HTMLCanvasElement>;

  @ViewChild('lightning', { static: true })
  private readonly lightningRef!: ElementRef<HTMLElement>;

  private ctx: CanvasRenderingContext2D | null = null;
  private raf = 0;
  private frame = 0;
  private cw = 0;
  private ch = 0;
  private dpr = 1;

  private keyRects: KeyRect[] = [];
  private fallingRain: RainStreak[] = [];
  private glassDrops: GlassDrop[] = [];
  private trails: Particle[] = [];
  private splatter: Particle[] = [];
  private impactRings: {
    keyRect: KeyRect | null;
    x: number;
    y: number;
    r: number;
    maxR: number;
    lineWidth: number;
    alpha: number;
  }[] = [];
  private bezelFlashes: { rect: KeyRect; x: number; y: number; alpha: number }[] = [];

  private mouseX = -999;
  private mouseY = -999;

  private windDeg = 12;
  private targetWindDeg = 12;
  private nextWindChange = performance.now() + 2800;
  private lastThunder = 0;

  private readonly fx = {
    intensity: 0.18,
    dropScale: 0.6,
    windDeg: 12,
    splashMode: 'storm' as 'off' | 'subtle' | 'storm',
  };

  private readonly onPointerDown = (event: PointerEvent) => {
    const target = event.target as HTMLElement | null;
    const key = target?.closest?.('.key-tile');
    if (key instanceof HTMLElement) this.scatterDropsOnKey(key);
  };

  private readonly onPointerMove = (event: PointerEvent) => {
    this.mouseX = event.clientX;
    this.mouseY = event.clientY;
  };

  private readonly onPointerLeave = () => {
    this.mouseX = -999;
    this.mouseY = -999;
  };

  private readonly onResize = () => this.resize();

  private readonly onVisibility = () => {
    if (document.hidden) this.pauseRain();
    else this.start();
  };

  private readonly loop = (time: number) => {
    this.frame += 1;
    if (this.frame % 24 === 0) this.cacheKeyRects();
    this.updateNaturalWind(time);
    this.updateAndDrawRain();
    this.raf = requestAnimationFrame(this.loop);
  };

  ngAfterViewInit(): void {
    const canvas = this.canvasRef.nativeElement;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    this.ctx = ctx;
    this.resize();
    this.cacheKeyRects();
    this.seedInitialDrops();
    window.addEventListener('resize', this.onResize);
    window.addEventListener('pointermove', this.onPointerMove);
    window.addEventListener('pointerdown', this.onPointerDown, true);
    window.addEventListener('blur', this.onPointerLeave);
    document.addEventListener('visibilitychange', this.onVisibility);
    this.start();
  }

  ngOnDestroy(): void {
    cancelAnimationFrame(this.raf);
    window.removeEventListener('resize', this.onResize);
    window.removeEventListener('pointermove', this.onPointerMove);
    window.removeEventListener('pointerdown', this.onPointerDown, true);
    window.removeEventListener('blur', this.onPointerLeave);
    document.removeEventListener('visibilitychange', this.onVisibility);
  }

  private start(): void {
    cancelAnimationFrame(this.raf);
    this.raf = requestAnimationFrame(this.loop);
  }

  private pauseRain(): void {
    cancelAnimationFrame(this.raf);
  }

  private resize(): void {
    const canvas = this.canvasRef.nativeElement;
    this.dpr = Math.min(window.devicePixelRatio || 1, 2);
    this.cw = window.innerWidth;
    this.ch = window.innerHeight;
    canvas.width = Math.max(1, Math.floor(this.cw * this.dpr));
    canvas.height = Math.max(1, Math.floor(this.ch * this.dpr));
    this.ctx?.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);
    this.cacheKeyRects();
  }

  private cacheKeyRects(): void {
    const els = document.querySelectorAll<HTMLElement>('.key-tile, .key-empty');
    const rects: KeyRect[] = [];
    els.forEach((el) => {
      const r = el.getBoundingClientRect();
      rects.push({
        el,
        isKey: el.classList.contains('key-tile'),
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
        width: r.width,
        height: r.height,
      });
    });
    this.keyRects = rects;
  }

  private spawnRainStreak(): RainStreak {
    const z = 0.25 + Math.random() * 0.95;
    return {
      x: Math.random() * (this.cw + 220) - 110,
      y: -40 - Math.random() * this.ch * 0.35,
      z,
      speed: 10 + z * 16,
      len: 14 + z * 28,
      alpha: 0.18 + z * 0.36,
    };
  }

  private spawnGlassDrop(
    rect: KeyRect,
    customX?: number,
    customY?: number,
    customR?: number,
  ): void {
    if (this.glassDrops.length > 260) return;
    const baseR = (1.6 + Math.random() * 2.5) * this.fx.dropScale;
    this.glassDrops.push({
      keyEl: rect.el,
      keyBottom: rect.bottom,
      x: customX ?? rect.left + 8 + Math.random() * (rect.width - 16),
      y: customY ?? rect.top + 8 + Math.random() * (rect.height - 16),
      r: customR ?? baseR,
      vy: 0,
      vx: 0,
      wobble: Math.random() * Math.PI * 2,
      sliding: false,
      fling: false,
    });
  }

  private seedInitialDrops(): void {
    this.glassDrops = [];
    for (const r of this.keyRects) {
      const count = r.isKey ? 4 : 1;
      for (let i = 0; i < count; i += 1) this.spawnGlassDrop(r);
    }
  }

  private scatterDropsOnKey(el: HTMLElement): void {
    for (const d of this.glassDrops) {
      if (d.keyEl === el) {
        d.fling = true;
        d.vx = (Math.random() - 0.5) * 9;
        d.vy = -2 - Math.random() * 5;
      }
    }
    const r = this.keyRects.find((k) => k.el === el);
    if (!r) return;
    for (let i = 0; i < 10; i += 1) {
      this.splatter.push({
        x: r.left + r.width * 0.2 + Math.random() * r.width * 0.6,
        y: r.top + r.height * 0.2 + Math.random() * r.height * 0.6,
        vx: (Math.random() - 0.5) * 8,
        vy: -1 - Math.random() * 5,
        r: 1 + Math.random() * 1.8,
        alpha: 0.9,
      });
    }
  }

  private triggerKeyImpact(rect: KeyRect): void {
    const hitTopEdge = Math.random() < 0.45;
    const ix = rect.left + 12 + Math.random() * Math.max(10, rect.width - 24);
    const iy = hitTopEdge
      ? rect.top + 2 + Math.random() * 8
      : rect.top + 10 + Math.random() * Math.max(10, rect.height - 20);

    const roll = Math.random();
    const impactScale =
      roll < 0.6
        ? 0.4 + Math.random() * 0.25
        : roll < 0.85
          ? 0.65 + Math.random() * 0.25
          : 0.95 + Math.random() * 0.25;

    this.bezelFlashes.push({ rect, x: ix, y: iy, alpha: 0.45 + impactScale * 0.45 });
    this.impactRings.push({
      keyRect: rect,
      x: ix,
      y: iy,
      r: 1.5,
      maxR: (14 + Math.random() * 18) * impactScale,
      lineWidth: 0.9 + impactScale * 1.15,
      alpha: 0.48 + impactScale * 0.42,
    });

    const baseCount =
      this.fx.splashMode === 'storm'
        ? 6 + Math.floor(Math.random() * 7)
        : 4 + Math.floor(Math.random() * 3);
    const count = Math.max(2, Math.round(baseCount * impactScale));
    for (let i = 0; i < count; i += 1) {
      const angle = -Math.PI + Math.random() * Math.PI;
      const speed = (1.3 + Math.random() * 3.4) * (0.55 + impactScale * 0.55);
      this.splatter.push({
        x: ix,
        y: iy,
        vx: Math.cos(angle) * speed * (0.8 + Math.random() * 0.5),
        vy: Math.sin(angle) * speed - (0.5 + impactScale * 0.4),
        r:
          (0.7 + Math.random() * 1.3) *
          Math.max(0.6, this.fx.dropScale) *
          (0.6 + impactScale * 0.45),
        alpha: 0.72 + impactScale * 0.24,
        glossy: true,
        canStick: Math.random() < 0.22 + impactScale * 0.18,
        targetRect: rect,
      });
    }
  }

  private triggerThunder(): void {
    const el = this.lightningRef?.nativeElement;
    if (!el) return;
    el.style.opacity = '0.92';
    window.setTimeout(() => (el.style.opacity = '0.2'), 75);
    window.setTimeout(() => (el.style.opacity = '0.78'), 135);
    window.setTimeout(() => (el.style.opacity = '0'), 340);
  }

  private updateNaturalWind(now: number): void {
    if (now >= this.nextWindChange) {
      this.targetWindDeg = Math.round(Math.random() * 48 - 24);
      this.nextWindChange = now + 3000 + Math.random() * 4000;
    }
    this.windDeg += (this.targetWindDeg - this.windDeg) * 0.012;
    const gust = Math.sin(now * 0.0012) * 1.8;
    this.fx.windDeg = this.windDeg + gust;

    if (now - this.lastThunder > 9000 + Math.random() * 8000) {
      this.lastThunder = now;
      this.triggerThunder();
    }
  }

  private roundedRectPath(
    ctx: CanvasRenderingContext2D,
    x: number,
    y: number,
    w: number,
    h: number,
    r: number,
  ): void {
    const radius = Math.min(r, w / 2, h / 2);
    ctx.beginPath();
    ctx.moveTo(x + radius, y);
    ctx.arcTo(x + w, y, x + w, y + h, radius);
    ctx.arcTo(x + w, y + h, x, y + h, radius);
    ctx.arcTo(x, y + h, x, y, radius);
    ctx.arcTo(x, y, x + w, y, radius);
    ctx.closePath();
  }

  private draw3DDroplet(ctx: CanvasRenderingContext2D, d: GlassDrop): void {
    const r = d.r;
    ctx.save();
    ctx.translate(d.x, d.y);
    ctx.scale(d.sliding ? 0.86 : 1, d.sliding ? 1.28 : 1.05);

    ctx.beginPath();
    ctx.arc(0.8, 1.8, r * 1.04, 0, Math.PI * 2);
    ctx.fillStyle = 'rgba(0, 0, 0, 0.42)';
    ctx.fill();

    const bodyGrad = ctx.createRadialGradient(-r * 0.3, -r * 0.35, r * 0.1, 0, 0, r * 1.05);
    bodyGrad.addColorStop(0, 'rgba(255, 255, 255, 0.42)');
    bodyGrad.addColorStop(0.45, `rgba(${DROP_RGB}, 0.16)`);
    bodyGrad.addColorStop(0.88, 'rgba(10, 18, 35, 0.45)');
    bodyGrad.addColorStop(1, `rgba(${DROP_RGB}, 0.65)`);
    ctx.beginPath();
    ctx.arc(0, 0, r, 0, Math.PI * 2);
    ctx.fillStyle = bodyGrad;
    ctx.fill();

    ctx.beginPath();
    ctx.arc(-r * 0.33, -r * 0.33, Math.max(0.7, r * 0.28), 0, Math.PI * 2);
    ctx.fillStyle = 'rgba(255, 255, 255, 0.92)';
    ctx.fill();

    ctx.beginPath();
    ctx.arc(r * 0.18, r * 0.25, Math.max(0.5, r * 0.18), 0, Math.PI * 2);
    ctx.fillStyle = `rgba(${DROP_RGB}, 0.55)`;
    ctx.fill();

    ctx.restore();
  }

  private updateAndDrawRain(): void {
    const ctx = this.ctx;
    if (!ctx) return;
    ctx.clearRect(0, 0, this.cw, this.ch);

    const windRad = (this.fx.windDeg * Math.PI) / 180;
    const windX = Math.sin(windRad);
    const targetRainCount = Math.floor(24 + this.fx.intensity * 135);

    while (this.fallingRain.length < targetRainCount) {
      this.fallingRain.push(this.spawnRainStreak());
    }
    if (this.fallingRain.length > targetRainCount) {
      this.fallingRain.length = targetRainCount;
    }

    ctx.lineCap = 'round';
    for (let i = 0; i < this.fallingRain.length; i += 1) {
      const s = this.fallingRain[i];
      if (!s) continue;
      let dx = windX * s.speed * 0.85;
      const dy = s.speed;

      const distX = s.x - this.mouseX;
      const distY = s.y - this.mouseY;
      const dist = Math.hypot(distX, distY);
      if (dist < 85 && dist > 1) {
        const push = (1 - dist / 85) * 3.5;
        dx += (distX / dist) * push;
      }

      s.x += dx;
      s.y += dy;

      const tailX = s.x - windX * s.len;
      const tailY = s.y - s.len;

      const streakGrad = ctx.createLinearGradient(tailX, tailY, s.x, s.y);
      streakGrad.addColorStop(0, `rgba(${RAIN_RGB}, 0)`);
      streakGrad.addColorStop(0.75, `rgba(${RAIN_RGB}, ${s.alpha * 0.65})`);
      streakGrad.addColorStop(1, `rgba(255, 255, 255, ${Math.min(0.85, s.alpha * 1.15)})`);
      ctx.beginPath();
      ctx.moveTo(tailX, tailY);
      ctx.lineTo(s.x, s.y);
      ctx.strokeStyle = streakGrad;
      ctx.lineWidth = 0.5 + s.z * 0.75;
      ctx.stroke();

      if (s.y > this.ch + 40 || s.x < -120 || s.x > this.cw + 120) {
        this.fallingRain[i] = this.spawnRainStreak();
      }
    }

    if (this.keyRects.length > 0 && Math.random() < 0.14 + this.fx.intensity * 0.45) {
      const chosen = this.keyRects[Math.floor(Math.random() * this.keyRects.length)];
      if (chosen && (chosen.isKey || Math.random() < 0.35)) this.spawnGlassDrop(chosen);
    }

    if (this.keyRects.length > 0 && this.fx.splashMode !== 'off') {
      const impactChance =
        this.fx.splashMode === 'storm'
          ? 0.025 + this.fx.intensity * 0.055
          : 0.01 + this.fx.intensity * 0.02;
      if (Math.random() < impactChance) {
        const active = this.keyRects.filter((k) => k.isKey);
        const pickActive = active.length > 0 && Math.random() < 0.72;
        const pool = pickActive ? active : this.keyRects;
        const target = pool[Math.floor(Math.random() * pool.length)];
        if (target) this.triggerKeyImpact(target);
      }
    }

    // Bezel impact flashes (clipped to key bounds).
    for (let i = this.bezelFlashes.length - 1; i >= 0; i -= 1) {
      const f = this.bezelFlashes[i];
      if (!f) continue;
      f.alpha -= 0.045;
      if (f.alpha <= 0) {
        this.bezelFlashes.splice(i, 1);
        continue;
      }
      ctx.save();
      this.roundedRectPath(ctx, f.rect.left, f.rect.top, f.rect.width, f.rect.height, 14);
      ctx.clip();
      const bloom = ctx.createRadialGradient(f.x, f.y, 1, f.x, f.y, 38);
      bloom.addColorStop(0, `rgba(255, 255, 255, ${f.alpha * 0.52})`);
      bloom.addColorStop(0.5, `rgba(${DROP_RGB}, ${f.alpha * 0.18})`);
      bloom.addColorStop(1, 'transparent');
      ctx.fillStyle = bloom;
      ctx.fill();
      ctx.restore();
    }

    // Expanding crown ripple / shockwave rings.
    for (let i = this.impactRings.length - 1; i >= 0; i -= 1) {
      const ring = this.impactRings[i];
      if (!ring) continue;
      ring.r += (ring.maxR - ring.r) * 0.18 + 0.65;
      ring.alpha -= 0.042;
      ring.lineWidth = Math.max(0.5, ring.lineWidth * 0.94);
      if (ring.alpha <= 0 || ring.r >= ring.maxR) {
        this.impactRings.splice(i, 1);
        continue;
      }
      ctx.save();
      if (ring.keyRect) {
        this.roundedRectPath(
          ctx,
          ring.keyRect.left,
          ring.keyRect.top,
          ring.keyRect.width,
          ring.keyRect.height,
          14,
        );
        ctx.clip();
      }
      ctx.beginPath();
      ctx.ellipse(ring.x, ring.y, ring.r, ring.r * 0.58, 0, 0, Math.PI * 2);
      ctx.strokeStyle = `rgba(${DROP_RGB}, ${ring.alpha * 0.85})`;
      ctx.lineWidth = ring.lineWidth;
      ctx.stroke();
      if (ring.r > 5) {
        ctx.beginPath();
        ctx.ellipse(ring.x, ring.y, ring.r * 0.7, ring.r * 0.4, 0, 0, Math.PI * 2);
        ctx.strokeStyle = `rgba(255, 255, 255, ${ring.alpha * 0.45})`;
        ctx.lineWidth = 0.8;
        ctx.stroke();
      }
      ctx.restore();
    }

    // Faint wet glide trails.
    for (let i = this.trails.length - 1; i >= 0; i -= 1) {
      const tr = this.trails[i];
      if (!tr) continue;
      tr.alpha -= 0.014;
      if (tr.alpha <= 0) {
        this.trails.splice(i, 1);
        continue;
      }
      ctx.beginPath();
      ctx.arc(tr.x, tr.y, tr.r, 0, Math.PI * 2);
      ctx.fillStyle = `rgba(${DROP_RGB}, ${tr.alpha})`;
      ctx.fill();
    }

    // Update and merge windowpane droplets on keys.
    for (let i = this.glassDrops.length - 1; i >= 0; i -= 1) {
      const d = this.glassDrops[i];
      if (!d) continue;

      if (d.fling) {
        d.x += d.vx;
        d.y += d.vy;
        d.vy += 0.38;
        d.r *= 0.97;
        if (d.r < 0.4 || d.y > this.ch + 20) {
          this.glassDrops.splice(i, 1);
          continue;
        }
        this.draw3DDroplet(ctx, d);
        continue;
      }

      for (let j = i - 1; j >= 0; j -= 1) {
        const o = this.glassDrops[j];
        if (!o) continue;
        if (o.fling || o.keyEl !== d.keyEl) continue;
        const dist = Math.hypot(d.x - o.x, d.y - o.y);
        if (dist < (d.r + o.r) * 0.85) {
          o.r = Math.min(7.5 * this.fx.dropScale, Math.hypot(o.r, d.r) * 0.95);
          o.x = (o.x + d.x) * 0.5;
          o.y = (o.y + d.y) * 0.5;
          if (o.r > 4.2 * this.fx.dropScale) o.sliding = true;
          this.glassDrops.splice(i, 1);
          break;
        }
      }
      if (!this.glassDrops[i]) continue;

      const drop = this.glassDrops[i];
      if (!drop) continue;
      if (
        !drop.sliding &&
        (drop.r > 4.0 * this.fx.dropScale || Math.random() < 0.0028 * this.fx.intensity)
      ) {
        drop.sliding = true;
        drop.vy = 0.25 + Math.random() * 0.45;
      }

      if (drop.sliding) {
        drop.wobble += 0.14;
        drop.vy = Math.min(2.4 + drop.r * 0.28, drop.vy + 0.032);
        drop.x += Math.sin(drop.wobble) * 0.28;
        drop.y += drop.vy;

        if (Math.random() < 0.45) {
          this.trails.push({
            x: drop.x,
            y: drop.y - drop.r * 0.6,
            r: Math.max(0.7, drop.r * 0.28),
            alpha: 0.22,
            vx: 0,
            vy: 0,
          });
        }

        if (drop.y > drop.keyBottom + 2) {
          this.splatter.push({
            x: drop.x,
            y: drop.keyBottom + 1,
            vx: (Math.random() - 0.5) * 1.4,
            vy: 1.4 + Math.random() * 2.0,
            r: Math.max(1.0, drop.r * 0.36),
            alpha: 0.85,
            glossy: true,
          });
          this.glassDrops.splice(i, 1);
          continue;
        }
      }

      this.draw3DDroplet(ctx, drop);
    }

    // Splatter / dripping particles.
    for (let i = this.splatter.length - 1; i >= 0; i -= 1) {
      const p = this.splatter[i];
      if (!p) continue;
      p.vx *= 0.985;
      p.x += p.vx;
      p.y += p.vy;
      p.vy += 0.26;
      p.alpha -= p.glossy ? 0.024 : 0.03;

      if (
        p.canStick &&
        p.vy > 1.2 &&
        p.targetRect &&
        p.y > p.targetRect.top + 8 &&
        p.y < p.targetRect.bottom - 6 &&
        p.x > p.targetRect.left + 6 &&
        p.x < p.targetRect.right - 6
      ) {
        this.spawnGlassDrop(p.targetRect, p.x, p.y, Math.max(1.2, p.r * 0.95));
        this.splatter.splice(i, 1);
        continue;
      }

      if (p.alpha <= 0) {
        this.splatter.splice(i, 1);
        continue;
      }

      if (p.glossy) {
        ctx.save();
        ctx.globalAlpha = p.alpha;
        ctx.beginPath();
        ctx.arc(p.x, p.y, p.r, 0, Math.PI * 2);
        ctx.fillStyle = `rgba(${DROP_RGB}, 0.78)`;
        ctx.fill();
        ctx.beginPath();
        ctx.arc(p.x - p.r * 0.3, p.y - p.r * 0.3, Math.max(0.45, p.r * 0.35), 0, Math.PI * 2);
        ctx.fillStyle = 'rgba(255, 255, 255, 0.95)';
        ctx.fill();
        ctx.restore();
      } else {
        ctx.beginPath();
        ctx.arc(p.x, p.y, p.r, 0, Math.PI * 2);
        ctx.fillStyle = `rgba(${DROP_RGB}, ${p.alpha})`;
        ctx.fill();
      }
    }
  }
}
