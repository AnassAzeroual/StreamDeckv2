// Moon night atmosphere: a clear indigo starfield with twinkling stars,
// occasional shooting stars, and a silvery sparkle burst / ripple on key click.
// The full moon itself is a CSS background element behind the deck; this canvas
// adds the live sky. Runs delta-time based with mobile particle/scale limits.

import {
  AfterViewInit,
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  OnDestroy,
  ViewChild,
} from '@angular/core';

interface Star {
  nx: number;
  ny: number;
  r: number;
  alpha: number;
  speed: number;
  phase: number;
  depth: number;
  glint: boolean;
  tint: string;
}

interface ShootingStar {
  x: number;
  y: number;
  vx: number;
  vy: number;
  len: number;
  life: number;
  decay: number;
  width: number;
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
  selector: 'app-moon-overlay',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <div class="moon-overlay" aria-hidden="true">
      <canvas #skyCanvas class="moon-canvas"></canvas>
    </div>
  `,
  styles: `
    :host {
      position: fixed;
      inset: 0;
      z-index: 40;
      pointer-events: none;
    }

    .moon-overlay,
    .moon-canvas {
      position: absolute;
      inset: 0;
      width: 100%;
      height: 100%;
      pointer-events: none;
    }

    .moon-canvas {
      display: block;
    }
  `,
})
export class MoonOverlay implements AfterViewInit, OnDestroy {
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
    px: 0,
    py: 0,
    curPx: 0,
    curPy: 0,
    simTime: 0,
    nextShoot: 0.9,
  };

  private readonly stars: Star[] = [];
  private readonly shooting: ShootingStar[] = [];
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
    ripple.className = 'moon-key-ripple';
    const size = Math.max(rect.width, rect.height);
    ripple.style.width = ripple.style.height = `${size}px`;
    ripple.style.left = `${event.clientX - rect.left - size / 2}px`;
    ripple.style.top = `${event.clientY - rect.top - size / 2}px`;
    key.appendChild(ripple);
    window.setTimeout(() => ripple.remove(), 680);

    this.spawnSparkles(event.clientX, event.clientY, this.mobile ? 8 : 11);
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
    s.simTime += dt;
    s.curPx += (s.px - s.curPx) * Math.min(1, 0.06 * fs);
    s.curPy += (s.py - s.curPy) * Math.min(1, 0.06 * fs);
    s.nextShoot -= dt;
    if (s.nextShoot <= 0) {
      this.spawnShootingStar();
      if (Math.random() < 0.22) this.spawnShootingStar();
      s.nextShoot = this.mobile ? 2.6 + Math.random() * 3.2 : 2.0 + Math.random() * 3.0;
    }
    this.updateAndDraw(dt, fs);
  };

  ngAfterViewInit(): void {
    const canvas = this.canvasRef.nativeElement;
    this.ctx = canvas.getContext('2d');
    this.initStars();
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

  private initStars(): void {
    const count = this.mobile ? 120 : 190;
    const tints = ['226, 232, 240', '219, 228, 255', '203, 213, 225', '224, 231, 255'];
    for (let i = 0; i < count; i += 1) {
      const glint = i % 31 === 0;
      this.stars.push({
        nx: Math.random(),
        ny: Math.random(),
        r: glint ? 1.7 + Math.random() * 0.9 : 0.35 + Math.random() * 1.35,
        alpha: glint ? 0.8 + Math.random() * 0.2 : 0.32 + Math.random() * 0.58,
        speed: 0.5 + Math.random() * 2.1,
        phase: Math.random() * Math.PI * 2,
        depth: 0.35 + Math.random() * 0.65,
        glint,
        tint: tints[Math.floor(Math.random() * tints.length)] ?? '226, 232, 240',
      });
    }
  }

  private spawnShootingStar(): void {
    const fromTop = Math.random() < 0.55;
    const x = fromTop ? this.cw * (0.22 + Math.random() * 0.68) : this.cw + 20;
    const y = fromTop ? -20 : this.ch * (0.06 + Math.random() * 0.42);
    const speed = 300 + Math.random() * 260;
    const angle = (Math.PI * (0.72 + Math.random() * 0.13)) / 1;
    this.shooting.push({
      x,
      y,
      vx: Math.cos(angle) * speed,
      vy: Math.sin(angle) * speed,
      len: 80 + Math.random() * 120,
      life: 1,
      decay: 1 / (0.8 + Math.random() * 0.6),
      width: 1.3 + Math.random() * 1.3,
    });
  }

  private spawnSparkles(x: number, y: number, count: number): void {
    for (let i = 0; i < count; i += 1) {
      const angle = (Math.PI * 2 * i) / count + Math.random() * 0.5;
      const speed = 20 + Math.random() * 70;
      this.sparkles.push({
        x,
        y,
        vx: Math.cos(angle) * speed,
        vy: Math.sin(angle) * speed - 16,
        r: 1.4 + Math.random() * 2.2,
        life: 1,
        decay: 1.8 + Math.random() * 1.4,
      });
    }
  }

  private updateAndDraw(dt: number, fs: number): void {
    const ctx = this.ctx;
    if (!ctx) return;
    const { cw, ch } = this;
    ctx.clearRect(0, 0, cw, ch);

    // Twinkling stars with a gentle parallax layer.
    for (const star of this.stars) {
      const twinkle = 0.55 + 0.45 * Math.sin(this.state.simTime * star.speed + star.phase);
      const alpha = star.alpha * twinkle;
      const x = star.nx * cw + this.state.curPx * 14 * star.depth;
      const y = star.ny * ch + this.state.curPy * 10 * star.depth;
      ctx.beginPath();
      ctx.arc(x, y, star.r, 0, Math.PI * 2);
      ctx.fillStyle = `rgba(${star.tint}, ${alpha})`;
      ctx.fill();

      if (star.glint && alpha > 0.35) {
        const len = star.r * (3.2 + 1.8 * twinkle);
        ctx.strokeStyle = `rgba(226, 232, 240, ${alpha * 0.55})`;
        ctx.lineWidth = 0.8;
        ctx.beginPath();
        ctx.moveTo(x - len, y);
        ctx.lineTo(x + len, y);
        ctx.moveTo(x, y - len);
        ctx.lineTo(x, y + len);
        ctx.stroke();
      }
    }

    // Shooting stars with a glowing head and fading tail.
    for (let i = this.shooting.length - 1; i >= 0; i -= 1) {
      const s = this.shooting[i];
      if (!s) continue;
      s.x += s.vx * dt;
      s.y += s.vy * dt;
      s.life -= s.decay * dt;
      if (s.life <= 0 || s.y > ch + 80 || s.x < -140) {
        this.shooting.splice(i, 1);
        continue;
      }
      const mag = Math.hypot(s.vx, s.vy) || 1;
      const ux = s.vx / mag;
      const uy = s.vy / mag;
      const tailX = s.x - ux * s.len;
      const tailY = s.y - uy * s.len;
      const fade = Math.min(1, s.life * 1.6);
      const grad = ctx.createLinearGradient(tailX, tailY, s.x, s.y);
      grad.addColorStop(0, 'rgba(226, 232, 240, 0)');
      grad.addColorStop(0.72, `rgba(203, 213, 225, ${0.3 * fade})`);
      grad.addColorStop(1, `rgba(255, 255, 255, ${0.95 * fade})`);
      ctx.strokeStyle = grad;
      ctx.lineWidth = s.width;
      ctx.lineCap = 'round';
      ctx.beginPath();
      ctx.moveTo(tailX, tailY);
      ctx.lineTo(s.x, s.y);
      ctx.stroke();

      const head = ctx.createRadialGradient(s.x, s.y, 0, s.x, s.y, 6.5);
      head.addColorStop(0, `rgba(255, 255, 255, ${0.9 * fade})`);
      head.addColorStop(0.35, `rgba(224, 231, 255, ${0.45 * fade})`);
      head.addColorStop(1, 'rgba(224, 231, 255, 0)');
      ctx.fillStyle = head;
      ctx.beginPath();
      ctx.arc(s.x, s.y, 6.5, 0, Math.PI * 2);
      ctx.fill();
    }

    // Key-click star sparkles.
    for (let i = this.sparkles.length - 1; i >= 0; i -= 1) {
      const p = this.sparkles[i];
      if (!p) continue;
      p.x += p.vx * dt;
      p.y += p.vy * dt;
      p.vy += 34 * dt;
      p.life -= p.decay * dt;
      if (p.life <= 0) {
        this.sparkles.splice(i, 1);
        continue;
      }
      const alpha = Math.min(1, p.life * 1.4);
      ctx.save();
      ctx.globalAlpha = alpha;
      ctx.fillStyle = '#e0e7ff';
      ctx.beginPath();
      ctx.arc(p.x, p.y, p.r, 0, Math.PI * 2);
      ctx.fill();
      if (p.r > 2.6) {
        ctx.strokeStyle = `rgba(226, 232, 240, ${alpha * 0.65})`;
        ctx.lineWidth = 0.7;
        ctx.beginPath();
        ctx.moveTo(p.x - p.r * 2.6, p.y);
        ctx.lineTo(p.x + p.r * 2.6, p.y);
        ctx.moveTo(p.x, p.y - p.r * 2.6);
        ctx.lineTo(p.x, p.y + p.r * 2.6);
        ctx.stroke();
      }
      ctx.restore();
    }

    // Keep fs referenced for possible future frame-scaled effects.
    void fs;
  }
}
