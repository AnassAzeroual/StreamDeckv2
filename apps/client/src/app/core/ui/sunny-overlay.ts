// Full-window Samsung One UI weather-lock-screen atmosphere. Canvas2D draws a
// breathing sun bloom, volumetric god rays, drifting haze banks, lens-flare
// orbs, golden bokeh/dust motes and click sparkle bursts. It stays one canvas
// with normal alpha (no CSS blend layers), and runs delta-time based so phone
// and desktop match.

import {
  AfterViewInit,
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  OnDestroy,
  ViewChild,
} from '@angular/core';

interface HazeBank {
  x: number;
  y: number;
  rx: number;
  ry: number;
  speed: number;
  alpha: number;
  depth: number;
}

interface Mote {
  x: number;
  y: number;
  r: number;
  vy: number;
  vx: number;
  phase: number;
  alpha: number;
  depth: number;
  isBokeh: boolean;
}

interface Sparkle {
  x: number;
  y: number;
  vx: number;
  vy: number;
  r: number;
  life: number;
  decay: number;
}

@Component({
  selector: 'app-sunny-overlay',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <div class="sunny-overlay" aria-hidden="true">
      <canvas #skyCanvas class="sunny-canvas"></canvas>
    </div>
  `,
  styles: `
    :host {
      position: fixed;
      inset: 0;
      z-index: 40;
      pointer-events: none;
    }

    .sunny-overlay,
    .sunny-canvas {
      position: absolute;
      inset: 0;
      width: 100%;
      height: 100%;
      pointer-events: none;
    }

    .sunny-canvas {
      display: block;
    }
  `,
})
export class SunnyOverlay implements AfterViewInit, OnDestroy {
  @ViewChild('skyCanvas', { static: true })
  private readonly canvasRef!: ElementRef<HTMLCanvasElement>;

  private ctx: CanvasRenderingContext2D | null = null;
  private cw = 0;
  private ch = 0;
  private raf = 0;
  private resizeRaf = 0;
  private lastTime = 0;
  private lastFrame = 0;
  private resizeObserver: ResizeObserver | null = null;
  private readonly resizeTimers: number[] = [];
  private readonly mobile = /Android/i.test(navigator.userAgent) || window.innerWidth < 720;

  private readonly state = {
    sunIntensity: 1.0,
    drift: 0.95,
    pulse: 0,
    px: 0,
    py: 0,
    curPx: 0,
    curPy: 0,
    simTime: 0,
  };

  private readonly hazeBanks: HazeBank[] = [];
  private readonly motes: Mote[] = [];
  private readonly sparkles: Sparkle[] = [];

  private readonly onPointerMove = (event: PointerEvent) => {
    this.state.px = Math.max(-1, Math.min(1, (event.clientX / this.cw - 0.5) * 2));
    this.state.py = Math.max(-1, Math.min(1, (event.clientY / this.ch - 0.5) * 2));
  };

  private readonly onPointerReset = () => {
    this.state.px = 0;
    this.state.py = 0;
  };

  private readonly onPointerDown = (event: PointerEvent) => {
    const target = event.target as HTMLElement | null;
    const key = target?.closest?.('.key-tile');
    if (!(key instanceof HTMLElement)) return;

    const rect = key.getBoundingClientRect();
    const ripple = document.createElement('span');
    ripple.className = 'sunny-key-ripple';
    const size = Math.max(rect.width, rect.height);
    ripple.style.width = ripple.style.height = `${size}px`;
    ripple.style.left = `${event.clientX - rect.left - size / 2}px`;
    ripple.style.top = `${event.clientY - rect.top - size / 2}px`;
    key.appendChild(ripple);
    window.setTimeout(() => ripple.remove(), 680);

    this.spawnSparkleBurst(event.clientX, event.clientY, this.mobile ? 12 : 16);
    this.state.pulse = Math.max(this.state.pulse, 0.65);
  };

  private readonly onResize = () => {
    cancelAnimationFrame(this.resizeRaf);
    this.resizeRaf = requestAnimationFrame(() => this.resize());
  };

  private readonly onOrientation = () => {
    for (const timer of this.resizeTimers) clearTimeout(timer);
    this.resizeTimers.length = 0;
    this.resize();
    this.resizeTimers.push(window.setTimeout(() => this.resize(), 120));
    this.resizeTimers.push(window.setTimeout(() => this.resize(), 420));
  };

  private readonly onVisibility = () => {
    if (document.hidden) cancelAnimationFrame(this.raf);
    else this.start();
  };

  private readonly loop = (now: number) => {
    this.raf = requestAnimationFrame(this.loop);
    if (now - this.lastFrame < 15) return;
    const dt = this.lastTime === 0 ? 0 : Math.min(0.05, (now - this.lastTime) * 0.001);
    this.lastTime = now;
    this.lastFrame = now;
    const fs = dt * 60;
    const s = this.state;
    s.simTime += dt * Math.max(0.25, s.drift);
    s.curPx += (s.px - s.curPx) * Math.min(1, 0.07 * fs);
    s.curPy += (s.py - s.curPy) * Math.min(1, 0.07 * fs);
    s.pulse = Math.max(0, s.pulse - dt * 1.7);
    this.render(dt, fs);
  };

  ngAfterViewInit(): void {
    const canvas = this.canvasRef.nativeElement;
    this.ctx = canvas.getContext('2d');
    this.initParticles();
    this.resize();
    if (typeof ResizeObserver !== 'undefined') {
      this.resizeObserver = new ResizeObserver(() => this.onResize());
      this.resizeObserver.observe(document.documentElement);
    }
    window.addEventListener('pointermove', this.onPointerMove);
    window.addEventListener('pointerdown', this.onPointerDown, true);
    window.addEventListener('blur', this.onPointerReset);
    window.addEventListener('resize', this.onResize);
    window.addEventListener('orientationchange', this.onOrientation);
    window.visualViewport?.addEventListener('resize', this.onResize);
    document.addEventListener('visibilitychange', this.onVisibility);
    this.start();
  }

  ngOnDestroy(): void {
    cancelAnimationFrame(this.raf);
    cancelAnimationFrame(this.resizeRaf);
    for (const timer of this.resizeTimers) clearTimeout(timer);
    this.resizeObserver?.disconnect();
    window.removeEventListener('pointermove', this.onPointerMove);
    window.removeEventListener('pointerdown', this.onPointerDown, true);
    window.removeEventListener('blur', this.onPointerReset);
    window.removeEventListener('resize', this.onResize);
    window.removeEventListener('orientationchange', this.onOrientation);
    window.visualViewport?.removeEventListener('resize', this.onResize);
    document.removeEventListener('visibilitychange', this.onVisibility);
  }

  private start(): void {
    cancelAnimationFrame(this.raf);
    this.lastTime = 0;
    this.lastFrame = 0;
    this.raf = requestAnimationFrame(this.loop);
  }

  private resize(): void {
    const canvas = this.canvasRef.nativeElement;
    this.cw = window.innerWidth;
    this.ch = window.innerHeight;
    const dpr = this.mobile
      ? Math.min(window.devicePixelRatio || 1, 0.9)
      : Math.min(window.devicePixelRatio || 1, 1.25);
    const w = Math.max(1, Math.floor(this.cw * dpr));
    const h = Math.max(1, Math.floor(this.ch * dpr));
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }
    this.ctx?.setTransform(dpr, 0, 0, dpr, 0, 0);
  }

  private initParticles(): void {
    const hazeCount = this.mobile ? 6 : 8;
    const moteCount = this.mobile ? 30 : 42;
    for (let i = 0; i < hazeCount; i += 1) {
      this.hazeBanks.push({
        x: Math.random() * this.cw - 100,
        y: 90 + Math.random() * this.ch * 0.8,
        rx: 200 + Math.random() * 220,
        ry: 55 + Math.random() * 72,
        speed: 8 + Math.random() * 14,
        alpha: 0.1 + Math.random() * 0.1,
        depth: 0.35 + Math.random() * 0.45,
      });
    }
    for (let i = 0; i < moteCount; i += 1) {
      const isBokeh = i % 5 === 0;
      this.motes.push({
        x: Math.random() * this.cw,
        y: Math.random() * this.ch,
        r: isBokeh ? 10 + Math.random() * 18 : 1.4 + Math.random() * 3.6,
        vy: isBokeh ? 2 + Math.random() * 5 : 5 + Math.random() * 12,
        vx: -4 + Math.random() * 8,
        phase: Math.random() * Math.PI * 2,
        alpha: isBokeh ? 0.09 + Math.random() * 0.08 : 0.16 + Math.random() * 0.3,
        depth: isBokeh ? 0.75 + Math.random() * 0.5 : 0.4 + Math.random() * 0.65,
        isBokeh,
      });
    }
  }

  private spawnSparkleBurst(x: number, y: number, count: number): void {
    for (let i = 0; i < count; i += 1) {
      const angle = (Math.PI * 2 * i) / count + Math.random() * 0.4;
      const speed = 1.2 + Math.random() * 3.2;
      this.sparkles.push({
        x,
        y,
        vx: Math.cos(angle) * speed,
        vy: Math.sin(angle) * speed - 0.6,
        r: 1.5 + Math.random() * 2.8,
        life: 1,
        decay: 0.02 + Math.random() * 0.022,
      });
    }
  }

  private render(dt: number, fs: number): void {
    const ctx = this.ctx;
    if (!ctx) return;
    ctx.clearRect(0, 0, this.cw, this.ch);
    this.drawSunBloom(ctx);
    this.drawGodRays(ctx);
    this.drawHazeBanks(ctx, dt);
    this.drawLensFlare(ctx);
    this.drawMotesAndSparkles(ctx, dt, fs);
  }

  private drawSunBloom(ctx: CanvasRenderingContext2D): void {
    const t = this.state.simTime;
    const breath = 0.96 + 0.04 * Math.sin(t * 0.96);
    const cx = this.cw * 0.94 + this.state.curPx * 24;
    const cy = -this.ch * 0.12 + this.state.curPy * 16;
    const radius = Math.max(this.cw, this.ch) * 0.48;
    const grad = ctx.createRadialGradient(cx, cy, 0, cx, cy, radius);
    grad.addColorStop(0, `rgba(255, 252, 230, ${0.18 * breath})`);
    grad.addColorStop(0.32, `rgba(254, 240, 138, ${0.07 * breath})`);
    grad.addColorStop(0.55, `rgba(253, 186, 116, ${0.02 * breath})`);
    grad.addColorStop(0.74, 'rgba(255, 255, 255, 0)');
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, this.cw, this.ch);
  }

  private drawGodRays(ctx: CanvasRenderingContext2D): void {
    const { cw, ch } = this;
    const t = this.state.simTime;
    const originX = cw * 0.94 + this.state.curPx * 28;
    const originY = -75 + this.state.curPy * 18;
    const rayCount = 7;

    ctx.save();
    for (let i = 0; i < rayCount; i += 1) {
      const sway = Math.sin(t * 0.34 + i * 1.25) * 0.038;
      const angle = Math.PI * (0.56 + i * 0.072) + sway;
      const spread = 0.042 + (i % 3) * 0.024;
      const len = Math.max(cw, ch) * 1.55;
      const x1 = originX + Math.cos(angle - spread) * len;
      const y1 = originY + Math.sin(angle - spread) * len;
      const x2 = originX + Math.cos(angle + spread) * len;
      const y2 = originY + Math.sin(angle + spread) * len;
      const pulse = 0.66 + 0.34 * Math.sin(t * 0.6 + i * 1.8);
      const alpha = 0.08 * this.state.sunIntensity * pulse * (1 + this.state.pulse * 0.5);
      const grad = ctx.createLinearGradient(originX, originY, (x1 + x2) * 0.5, (y1 + y2) * 0.5);
      grad.addColorStop(0, `rgba(255, 252, 224, ${alpha})`);
      grad.addColorStop(0.45, `rgba(254, 240, 138, ${alpha * 0.5})`);
      grad.addColorStop(0.85, `rgba(255, 255, 255, ${alpha * 0.14})`);
      grad.addColorStop(1, 'rgba(255, 255, 255, 0)');
      ctx.fillStyle = grad;
      ctx.beginPath();
      ctx.moveTo(originX, originY);
      ctx.lineTo(x1, y1);
      ctx.lineTo(x2, y2);
      ctx.closePath();
      ctx.fill();
    }
    ctx.restore();
  }

  private drawHazeBanks(ctx: CanvasRenderingContext2D, dt: number): void {
    for (const h of this.hazeBanks) {
      h.x += h.speed * dt * this.state.drift;
      if (h.x - h.rx > this.cw + 60) {
        h.x = -h.rx - 40;
        h.y = 80 + Math.random() * Math.max(1, this.ch - 140);
      }
      const px = h.x + this.state.curPx * 24 * h.depth;
      const py = h.y + this.state.curPy * 14 * h.depth;
      const a = Math.min(0.22, h.alpha * this.state.drift * 0.6);

      ctx.save();
      ctx.translate(px, py);
      ctx.scale(1, h.ry / h.rx);
      const grad = ctx.createRadialGradient(0, 0, h.rx * 0.08, 0, 0, h.rx);
      grad.addColorStop(0, `rgba(255, 255, 255, ${a})`);
      grad.addColorStop(0.58, `rgba(255, 251, 235, ${a * 0.5})`);
      grad.addColorStop(1, 'rgba(255, 255, 255, 0)');
      ctx.fillStyle = grad;
      ctx.beginPath();
      ctx.arc(0, 0, h.rx, 0, Math.PI * 2);
      ctx.fill();
      ctx.restore();
    }
  }

  private drawLensFlare(ctx: CanvasRenderingContext2D): void {
    const { cw, ch } = this;
    const sunX = cw * 0.92 + this.state.curPx * 22;
    const sunY = ch * 0.06 + this.state.curPy * 16;
    const targetX = cw * 0.12 - this.state.curPx * 38;
    const targetY = ch * 0.88 - this.state.curPy * 28;
    const orbs = [
      { p: 0.24, r: 46, a: 0.05, warm: true },
      { p: 0.42, r: 18, a: 0.08, warm: false },
      { p: 0.58, r: 62, a: 0.035, warm: true },
      { p: 0.78, r: 28, a: 0.06, warm: false },
    ];

    ctx.save();
    for (const orb of orbs) {
      const ox = sunX + (targetX - sunX) * orb.p;
      const oy = sunY + (targetY - sunY) * orb.p;
      const alpha = orb.a * this.state.sunIntensity * (1 + this.state.pulse * 0.9);
      const grad = ctx.createRadialGradient(ox, oy, 2, ox, oy, orb.r);
      if (orb.warm) {
        grad.addColorStop(0, `rgba(255, 250, 210, ${alpha})`);
        grad.addColorStop(0.65, `rgba(253, 224, 71, ${alpha * 0.35})`);
        grad.addColorStop(1, 'rgba(255, 255, 255, 0)');
      } else {
        grad.addColorStop(0, `rgba(224, 242, 254, ${alpha})`);
        grad.addColorStop(0.7, `rgba(186, 230, 253, ${alpha * 0.35})`);
        grad.addColorStop(1, 'rgba(255, 255, 255, 0)');
      }
      ctx.fillStyle = grad;
      ctx.beginPath();
      ctx.arc(ox, oy, orb.r, 0, Math.PI * 2);
      ctx.fill();
    }
    ctx.restore();
  }

  private drawMotesAndSparkles(ctx: CanvasRenderingContext2D, dt: number, fs: number): void {
    for (const m of this.motes) {
      m.y -= m.vy * dt * this.state.drift;
      m.x += (m.vx + Math.sin(this.state.simTime * 0.9 + m.phase) * 5) * dt * this.state.drift;
      if (m.y < -28) {
        m.y = this.ch + 20;
        m.x = Math.random() * this.cw;
      }
      if (m.x < -28) m.x = this.cw + 20;
      if (m.x > this.cw + 28) m.x = -20;

      const twinkle = 0.65 + 0.35 * Math.sin(this.state.simTime * 1.7 + m.phase);
      const alpha = m.alpha * twinkle * this.state.sunIntensity;
      const mx = m.x + this.state.curPx * 18 * m.depth;
      const my = m.y + this.state.curPy * 12 * m.depth;

      ctx.save();
      if (m.isBokeh) {
        const g = ctx.createRadialGradient(mx, my, 1, mx, my, m.r);
        g.addColorStop(0, `rgba(255, 250, 210, ${alpha})`);
        g.addColorStop(0.75, `rgba(254, 240, 138, ${alpha * 0.35})`);
        g.addColorStop(1, 'rgba(255, 255, 255, 0)');
        ctx.fillStyle = g;
      } else {
        ctx.fillStyle = `rgba(255, 245, 184, ${alpha})`;
      }
      ctx.beginPath();
      ctx.arc(mx, my, m.r, 0, Math.PI * 2);
      ctx.fill();
      ctx.restore();
    }

    for (let i = this.sparkles.length - 1; i >= 0; i -= 1) {
      const s = this.sparkles[i];
      if (!s) continue;
      s.x += s.vx * fs;
      s.y += s.vy * fs;
      s.vy += 0.05 * fs;
      s.life -= s.decay * fs;
      if (s.life <= 0) {
        this.sparkles.splice(i, 1);
        continue;
      }
      ctx.save();
      ctx.globalAlpha = s.life;
      ctx.beginPath();
      ctx.arc(s.x, s.y, s.r, 0, Math.PI * 2);
      ctx.fillStyle = '#fef08a';
      ctx.fill();
      ctx.restore();
    }
  }
}
