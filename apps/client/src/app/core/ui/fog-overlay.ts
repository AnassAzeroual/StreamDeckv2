// Full-window volumetric fog, ported from the Foggy day reference. A single
// WebGL canvas combines the back mist + front wisps in one pass (no CSS
// mix-blend/opacity layers, avoiding Android compositor seams). Clicking a key
// sends a swirl impulse through the fog and drops a pearlescent ripple inside it.

import {
  AfterViewInit,
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  OnDestroy,
  ViewChild,
} from '@angular/core';

const VERTEX_SHADER_SRC = `
  attribute vec2 a_pos;
  void main() {
    gl_Position = vec4(a_pos, 0.0, 1.0);
  }
`;

const FRAGMENT_SHADER_SRC = `
  precision highp float;

  uniform vec2 u_res;
  uniform float u_time;
  uniform float u_density;
  uniform float u_wind;
  uniform float u_detail;
  uniform vec2 u_click;
  uniform float u_clickStrength;
  uniform float u_gustPos;
  uniform float u_gustActive;
  uniform float u_frostPulse;
  uniform vec3 u_colorDeep;
  uniform vec3 u_colorMid;
  uniform vec3 u_colorHigh;

  float hash(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
  }

  float noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    float a = hash(i);
    float b = hash(i + vec2(1.0, 0.0));
    float c = hash(i + vec2(0.0, 1.0));
    float d = hash(i + vec2(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
  }

  float fbm(vec2 p) {
    float val = 0.0;
    float amp = 0.5;
    mat2 rot = mat2(0.80, 0.60, -0.60, 0.80);
    for (int i = 0; i < __FBM_OCTAVES__; i++) {
      val += amp * noise(p);
      p = rot * p * 2.04 + vec2(1.7, 9.2);
      amp *= 0.5;
    }
    return val;
  }

  float ridgeFbm(vec2 p) {
    float val = 0.0;
    float amp = 0.52;
    mat2 rot = mat2(0.76, 0.65, -0.65, 0.76);
    for (int i = 0; i < __RIDGE_OCTAVES__; i++) {
      float n = noise(p);
      float r = 1.0 - abs(n * 2.0 - 1.0);
      val += amp * (r * r);
      p = rot * p * 2.12 + vec2(3.1, 4.7);
      amp *= 0.48;
    }
    return val;
  }

  void main() {
    vec2 uv = gl_FragCoord.xy / u_res;
    float aspect = u_res.x / max(u_res.y, 1.0);
    vec2 p = vec2((uv.x - 0.5) * aspect, uv.y - 0.5);

    vec2 cp = vec2((u_click.x - 0.5) * aspect, u_click.y - 0.5);
    vec2 cd = p - cp;
    float cDist = length(cd);
    float waveRadius = (1.0 - u_clickStrength) * 0.75;
    float waveRing = exp(-pow((cDist - waveRadius) * 8.5, 2.0)) * u_clickStrength;
    p += normalize(cd + 0.0001) * waveRing * 0.14;

    vec2 sp = vec2(p.x * 1.15, p.y * 3.15) * (0.95 + u_detail * 0.20);
    float t = u_time * 0.14;
    float driftX = t * (u_wind >= 0.0 ? 0.65 + u_wind * 1.4 : -0.65 + u_wind * 1.4);

    vec2 q = vec2(
      fbm(sp + vec2(-driftX * 0.55, 0.0)),
      fbm(sp + vec2(5.2 - driftX * 0.35, 1.3 + t * 0.18))
    );
    vec2 r = vec2(
      fbm(sp + 2.6 * q + vec2(1.7 - driftX * 0.9, 9.2 - t * 0.12)),
      fbm(sp + 2.3 * q + vec2(8.3 - driftX * 0.7, 2.8 + t * 0.15))
    );

    float baseMist = fbm(sp + 2.1 * r + vec2(-driftX * 0.4, 0.0));
    float ribbons = ridgeFbm(sp * 1.08 + 2.2 * q + vec2(-driftX * 0.85, 0.0));
    float densityField = mix(baseMist, ribbons, 0.46 + 0.12 * u_detail);
    densityField = smoothstep(0.18, 0.88, densityField);

    float lowerPool = smoothstep(0.95, 0.02, uv.y);
    float rowMask = mix(0.22, 1.05, pow(lowerPool, 1.15));

    float gx = abs(fract(uv.x * 5.0) - 0.5) * 2.0;
    float gy = abs(fract((uv.y - 0.04) * 6.4) - 0.5) * 2.0;
    float gapBoost = smoothstep(0.68, 0.98, max(gx, gy)) * 0.32;

    float gustBand = exp(-pow((uv.x - u_gustPos) * 5.2, 2.0)) * u_gustActive;

    float fogAmt = densityField * rowMask * (1.0 + gapBoost) * (0.45 + u_density * 1.05);
    fogAmt += gustBand * (0.18 + ribbons * 0.28);
    fogAmt += waveRing * (0.25 + ribbons * 0.35);

    float highlight = smoothstep(0.45, 0.92, ribbons * (0.65 + 0.35 * baseMist)) * (0.55 + u_frostPulse * 0.75 + gustBand * 0.65);

    vec3 backCol = mix(u_colorDeep, u_colorMid, clamp(fogAmt * 1.15, 0.0, 1.0));
    backCol = mix(backCol, u_colorHigh, clamp(highlight * (0.65 + 0.45 * lowerPool) + gustBand * 0.22, 0.0, 1.0));
    float backA = clamp(fogAmt * 0.88 + 0.14, 0.0, 1.0) * 0.55;

    float fgWisps = smoothstep(0.50, 0.96, ribbons * baseMist * 1.85);
    float fgA = fgWisps * rowMask * (0.16 + u_density * 0.22) + (gustBand * 0.16) + (waveRing * 0.22);
    fgA = clamp(fgA * 0.75, 0.0, 0.4);
    vec3 frontCol = u_colorHigh * (0.85 + 0.35 * u_frostPulse);

    float a = fgA + backA * (1.0 - fgA);
    vec3 rgb = (frontCol * fgA + backCol * backA * (1.0 - fgA)) / max(a, 0.0001);
    gl_FragColor = vec4(rgb, a);
  }
`;

interface FogLayer {
  gl: WebGLRenderingContext;
  program: WebGLProgram;
  uniforms: Record<string, WebGLUniformLocation | null>;
  canvas: HTMLCanvasElement;
}

const FOG_COLORS = {
  deep: [0.039, 0.059, 0.102],
  mid: [0.427, 0.482, 0.588],
  high: [0.796, 0.835, 0.91],
};

@Component({
  selector: 'app-fog-overlay',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <div class="fog-overlay" aria-hidden="true">
      <canvas #fogCanvas class="fog-canvas"></canvas>
    </div>
  `,
  styles: `
    :host {
      position: fixed;
      inset: 0;
      z-index: 40;
      pointer-events: none;
    }

    .fog-overlay,
    .fog-canvas {
      position: absolute;
      inset: 0;
      width: 100%;
      height: 100%;
      pointer-events: none;
    }

    .fog-canvas {
      display: block;
    }
  `,
})
export class FogOverlay implements AfterViewInit, OnDestroy {
  @ViewChild('fogCanvas', { static: true })
  private readonly fogCanvasRef!: ElementRef<HTMLCanvasElement>;

  private layer: FogLayer | null = null;
  private fallbackCtx: CanvasRenderingContext2D | null = null;
  private raf = 0;
  private lastTime = 0;
  private lastFrame = 0;
  private resizeRaf = 0;
  private resizeObserver: ResizeObserver | null = null;
  private readonly resizeTimers: number[] = [];
  private readonly mobile = /Android/i.test(navigator.userAgent) || window.innerWidth < 720;

  private readonly state = {
    density: 0.34,
    speed: 0.9,
    windDeg: 12,
    detail: 1.1,
    clickX: 0.5,
    clickY: 0.5,
    clickStrength: 0,
    gustPos: -0.5,
    gustActive: 0,
    frostPulse: 0,
    simTime: 0,
  };

  private readonly onPointerDown = (event: PointerEvent) => {
    const target = event.target as HTMLElement | null;
    const key = target?.closest?.('.key-tile');
    if (!(key instanceof HTMLElement)) return;
    const rect = key.getBoundingClientRect();
    const ripple = document.createElement('span');
    ripple.className = 'fog-key-ripple';
    const size = Math.max(rect.width, rect.height);
    ripple.style.width = ripple.style.height = `${size}px`;
    ripple.style.left = `${event.clientX - rect.left - size / 2}px`;
    ripple.style.top = `${event.clientY - rect.top - size / 2}px`;
    key.appendChild(ripple);
    window.setTimeout(() => ripple.remove(), 750);

    this.state.clickX = (rect.left + rect.width * 0.5) / window.innerWidth;
    this.state.clickY = 1 - (rect.top + rect.height * 0.5) / window.innerHeight;
    this.state.clickStrength = 1;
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

  private readonly onContextLost = (event: Event) => {
    event.preventDefault();
    cancelAnimationFrame(this.raf);
  };

  private readonly onContextRestored = () => {
    this.layer = this.createLayer(this.fogCanvasRef.nativeElement);
    this.resize();
    this.start();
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
    const s = this.state;
    s.simTime += dt * s.speed;
    s.clickStrength = s.clickStrength > 0.002 ? s.clickStrength * 0.96 : 0;
    s.frostPulse = s.frostPulse > 0.002 ? s.frostPulse * 0.965 : 0;
    if (s.gustActive > 0.002) {
      s.gustPos += dt * 0.95;
      s.gustActive *= 0.988;
      if (s.gustPos > 1.45) s.gustActive = 0;
    }
    this.render();
  };

  ngAfterViewInit(): void {
    const canvas = this.fogCanvasRef.nativeElement;
    this.layer = this.createLayer(canvas);
    if (!this.layer) this.fallbackCtx = canvas.getContext('2d');
    this.resize();
    canvas.addEventListener('webglcontextlost', this.onContextLost);
    canvas.addEventListener('webglcontextrestored', this.onContextRestored);
    if (typeof ResizeObserver !== 'undefined') {
      this.resizeObserver = new ResizeObserver(() => this.onResize());
      this.resizeObserver.observe(document.documentElement);
    }
    window.addEventListener('pointerdown', this.onPointerDown, true);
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
    const canvas = this.fogCanvasRef.nativeElement;
    canvas.removeEventListener('webglcontextlost', this.onContextLost);
    canvas.removeEventListener('webglcontextrestored', this.onContextRestored);
    window.removeEventListener('pointerdown', this.onPointerDown, true);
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
    const canvas = this.fogCanvasRef.nativeElement;
    const scale = this.mobile
      ? Math.min(window.devicePixelRatio || 1, 0.9)
      : Math.min(window.devicePixelRatio || 1, 1.25);
    const w = Math.max(1, Math.floor(window.innerWidth * scale));
    const h = Math.max(1, Math.floor(window.innerHeight * scale));
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }
    this.layer?.gl.viewport(0, 0, w, h);
  }

  private createLayer(canvas: HTMLCanvasElement): FogLayer | null {
    const gl = canvas.getContext('webgl', {
      alpha: true,
      premultipliedAlpha: false,
      antialias: false,
    });
    if (!gl) return null;

    const compile = (type: number, src: string): WebGLShader | null => {
      const shader = gl.createShader(type);
      if (!shader) return null;
      gl.shaderSource(shader, src);
      gl.compileShader(shader);
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
        console.warn('Fog shader error:', gl.getShaderInfoLog(shader));
        return null;
      }
      return shader;
    };

    const vs = compile(gl.VERTEX_SHADER, VERTEX_SHADER_SRC);
    const fragment = FRAGMENT_SHADER_SRC.replace(
      '__FBM_OCTAVES__',
      this.mobile ? '4' : '5',
    ).replace('__RIDGE_OCTAVES__', this.mobile ? '3' : '4');
    const fs = compile(gl.FRAGMENT_SHADER, fragment);
    if (!vs || !fs) return null;

    const program = gl.createProgram();
    if (!program) return null;
    gl.attachShader(program, vs);
    gl.attachShader(program, fs);
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return null;

    const buf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, buf);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);
    const aPos = gl.getAttribLocation(program, 'a_pos');
    gl.enableVertexAttribArray(aPos);
    gl.vertexAttribPointer(aPos, 2, gl.FLOAT, false, 0, 0);

    return {
      gl,
      program,
      canvas,
      uniforms: {
        res: gl.getUniformLocation(program, 'u_res'),
        time: gl.getUniformLocation(program, 'u_time'),
        density: gl.getUniformLocation(program, 'u_density'),
        wind: gl.getUniformLocation(program, 'u_wind'),
        detail: gl.getUniformLocation(program, 'u_detail'),
        click: gl.getUniformLocation(program, 'u_click'),
        clickStrength: gl.getUniformLocation(program, 'u_clickStrength'),
        gustPos: gl.getUniformLocation(program, 'u_gustPos'),
        gustActive: gl.getUniformLocation(program, 'u_gustActive'),
        frostPulse: gl.getUniformLocation(program, 'u_frostPulse'),
        colorDeep: gl.getUniformLocation(program, 'u_colorDeep'),
        colorMid: gl.getUniformLocation(program, 'u_colorMid'),
        colorHigh: gl.getUniformLocation(program, 'u_colorHigh'),
      },
    };
  }

  private render(): void {
    if (this.layer) {
      this.renderLayer(this.layer);
      return;
    }
    this.renderFallback();
  }

  private renderLayer(layer: FogLayer): void {
    const { gl, program, uniforms, canvas } = layer;
    const s = this.state;
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.disable(gl.BLEND);
    gl.useProgram(program);
    gl.uniform2f(uniforms['res'] ?? null, canvas.width, canvas.height);
    gl.uniform1f(uniforms['time'] ?? null, s.simTime);
    gl.uniform1f(uniforms['density'] ?? null, s.density);
    gl.uniform1f(uniforms['wind'] ?? null, s.windDeg / 25);
    gl.uniform1f(uniforms['detail'] ?? null, s.detail);
    gl.uniform2f(uniforms['click'] ?? null, s.clickX, s.clickY);
    gl.uniform1f(uniforms['clickStrength'] ?? null, s.clickStrength);
    gl.uniform1f(uniforms['gustPos'] ?? null, s.gustPos);
    gl.uniform1f(uniforms['gustActive'] ?? null, s.gustActive);
    gl.uniform1f(uniforms['frostPulse'] ?? null, s.frostPulse);
    gl.uniform3fv(uniforms['colorDeep'] ?? null, FOG_COLORS.deep);
    gl.uniform3fv(uniforms['colorMid'] ?? null, FOG_COLORS.mid);
    gl.uniform3fv(uniforms['colorHigh'] ?? null, FOG_COLORS.high);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  }

  private renderFallback(): void {
    const ctx = this.fallbackCtx;
    const canvas = this.fogCanvasRef.nativeElement;
    if (!ctx) return;
    const w = canvas.width;
    const h = canvas.height;
    ctx.clearRect(0, 0, w, h);
    for (let i = 0; i < 6; i += 1) {
      const y = (h / 7) * (i + 1);
      ctx.beginPath();
      for (let x = 0; x <= w; x += 24) {
        const yy = y + Math.sin(x * 0.006 + this.state.simTime * 0.4 + i) * 28;
        if (x === 0) ctx.moveTo(x, yy);
        else ctx.lineTo(x, yy);
      }
      ctx.strokeStyle = `rgba(170, 188, 218, ${0.12 * this.state.density})`;
      ctx.lineWidth = 48;
      ctx.stroke();
    }
  }
}
