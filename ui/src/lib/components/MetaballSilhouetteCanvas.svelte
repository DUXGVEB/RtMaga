<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import type { RectLike } from "../flexCardMotion";

  let {
    active = false,
    showProxyCard = false,
    pillOpacity = 1,
    silhouetteOpacity = 1,
    pillRect,
    proxyCardRect,
    sminKPx = 0,
    squircleRadiusPx = 22,
    cardTiltZDeg = 0,
    viewportWidth = 412,
    viewportHeight = 820,
  }: {
    active?: boolean;
    showProxyCard?: boolean;
    pillOpacity?: number;
    silhouetteOpacity?: number;
    pillRect: RectLike;
    proxyCardRect: RectLike;
    sminKPx?: number;
    squircleRadiusPx?: number;
    cardTiltZDeg?: number;
    viewportWidth?: number;
    viewportHeight?: number;
  } = $props();

  type CachedUniforms = {
    uResolution: WebGLUniformLocation | null;
    uPillBox: WebGLUniformLocation | null;
    uCardBox: WebGLUniformLocation | null;
    uShowCard: WebGLUniformLocation | null;
    uPillOpacity: WebGLUniformLocation | null;
    uSilhouetteOpacity: WebGLUniformLocation | null;
    uSminK: WebGLUniformLocation | null;
    uSquircleR: WebGLUniformLocation | null;
    uTiltRad: WebGLUniformLocation | null;
  };

  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let gl: WebGL2RenderingContext | WebGLRenderingContext | null = null;
  let glProgram: WebGLProgram | null = null;
  let glBuffer: WebGLBuffer | null = null;
  let uniforms: CachedUniforms | null = null;
  let useCssFallback = $state(false);

  const VERT_SRC = `
    attribute vec2 aPos;
    varying vec2 vUv;
    void main() {
      vUv = aPos * 0.5 + 0.5;
      gl_Position = vec4(aPos, 0.0, 1.0);
    }
  `;

  const FRAG_SRC = `
    precision highp float;
    varying vec2 vUv;
    uniform vec2 uResolution;
    uniform vec4 uPillBox;
    uniform vec4 uCardBox;
    uniform float uShowCard;
    uniform float uPillOpacity;
    uniform float uSilhouetteOpacity;
    uniform float uSminK;
    uniform float uSquircleR;
    uniform float uTiltRad;

    float sdSquircle(vec2 p, vec2 halfSize, float r) {
      float safeR = clamp(r, 0.0, min(halfSize.x, halfSize.y));
      vec2 q = abs(p) - (halfSize - vec2(safeR));
      vec2 m = max(q, 0.0);
      vec2 m2 = m * m;
      float outside = pow(m2.x * m2.x + m2.y * m2.y, 0.25);
      float inside = min(max(q.x, q.y), 0.0);
      return outside + inside - safeR;
    }

    float smin(float a, float b, float k) {
      if (k <= 0.001) return min(a, b);
      float h = max(k - abs(a - b), 0.0) / k;
      return min(a, b) - h * h * k * 0.25;
    }

    void main() {
      vec2 fragPx = vec2(vUv.x * uResolution.x, (1.0 - vUv.y) * uResolution.y);

      vec2 pillHalf = uPillBox.zw * 0.5;
      vec2 pillCenter = uPillBox.xy + pillHalf;
      float pillR = min(pillHalf.x, pillHalf.y);
      float dPill = sdSquircle(fragPx - pillCenter, pillHalf, pillR);

      float d = dPill;
      if (uShowCard > 0.5) {
        vec2 cardHalf = uCardBox.zw * 0.5;
        vec2 cardCenter = uCardBox.xy + cardHalf;
        vec2 rel = fragPx - cardCenter;
        float c = cos(-uTiltRad);
        float s = sin(-uTiltRad);
        vec2 rotRel = vec2(rel.x * c - rel.y * s, rel.x * s + rel.y * c);
        float dCard = sdSquircle(rotRel, cardHalf, uSquircleR);
        d = smin(dPill, dCard, uSminK);
      }

      float aa = 1.25;
      float alpha = (1.0 - smoothstep(-0.5 * aa, 0.5 * aa, d)) * clamp(uSilhouetteOpacity, 0.0, 1.0);
      if (uShowCard <= 0.5) {
        alpha *= clamp(uPillOpacity, 0.0, 1.0);
      }
      if (alpha <= 0.002) discard;
      gl_FragColor = vec4(0.0, 0.0, 0.0, alpha);
    }
  `;

  function compileShader(
    context: WebGL2RenderingContext | WebGLRenderingContext,
    type: number,
    src: string
  ): WebGLShader | null {
    const shader = context.createShader(type);
    if (!shader) return null;
    context.shaderSource(shader, src);
    context.compileShader(shader);
    if (!context.getShaderParameter(shader, context.COMPILE_STATUS)) {
      context.deleteShader(shader);
      return null;
    }
    return shader;
  }

  function releaseGlResources(loseContext = false) {
    if (gl) {
      if (glBuffer) gl.deleteBuffer(glBuffer);
      if (glProgram) gl.deleteProgram(glProgram);
      if (loseContext) {
        try {
          gl.getExtension("WEBGL_lose_context")?.loseContext();
        } catch {
          // Ignore if extension unavailable.
        }
      }
    }
    glBuffer = null;
    glProgram = null;
    uniforms = null;
    gl = null;
  }

  function initRenderer(): boolean {
    if (!canvasEl) {
      useCssFallback = true;
      return false;
    }
    const context =
      (canvasEl.getContext("webgl2", {
        alpha: true,
        antialias: false,
        premultipliedAlpha: false,
      }) as WebGL2RenderingContext | null) ??
      (canvasEl.getContext("webgl", {
        alpha: true,
        antialias: false,
        premultipliedAlpha: false,
      }) as WebGLRenderingContext | null);

    if (!context || context.isContextLost()) {
      useCssFallback = true;
      return false;
    }

    const vs = compileShader(context, context.VERTEX_SHADER, VERT_SRC);
    const fs = compileShader(context, context.FRAGMENT_SHADER, FRAG_SRC);
    if (!vs || !fs) {
      if (vs) context.deleteShader(vs);
      if (fs) context.deleteShader(fs);
      useCssFallback = true;
      return false;
    }

    const program = context.createProgram();
    if (!program) {
      context.deleteShader(vs);
      context.deleteShader(fs);
      useCssFallback = true;
      return false;
    }
    context.attachShader(program, vs);
    context.attachShader(program, fs);
    context.linkProgram(program);
    context.deleteShader(vs);
    context.deleteShader(fs);

    if (!context.getProgramParameter(program, context.LINK_STATUS)) {
      context.deleteProgram(program);
      useCssFallback = true;
      return false;
    }

    const buf = context.createBuffer();
    if (!buf) {
      context.deleteProgram(program);
      useCssFallback = true;
      return false;
    }
    context.bindBuffer(context.ARRAY_BUFFER, buf);
    context.bufferData(
      context.ARRAY_BUFFER,
      new Float32Array([-1, -1, 1, -1, -1, 1, -1, 1, 1, -1, 1, 1]),
      context.STATIC_DRAW
    );

    const loc = context.getAttribLocation(program, "aPos");
    context.enableVertexAttribArray(loc);
    context.vertexAttribPointer(loc, 2, context.FLOAT, false, 0, 0);

    uniforms = {
      uResolution: context.getUniformLocation(program, "uResolution"),
      uPillBox: context.getUniformLocation(program, "uPillBox"),
      uCardBox: context.getUniformLocation(program, "uCardBox"),
      uShowCard: context.getUniformLocation(program, "uShowCard"),
      uPillOpacity: context.getUniformLocation(program, "uPillOpacity"),
      uSilhouetteOpacity: context.getUniformLocation(program, "uSilhouetteOpacity"),
      uSminK: context.getUniformLocation(program, "uSminK"),
      uSquircleR: context.getUniformLocation(program, "uSquircleR"),
      uTiltRad: context.getUniformLocation(program, "uTiltRad"),
    };

    gl = context;
    glProgram = program;
    glBuffer = buf;
    useCssFallback = false;
    return true;
  }

  function drawFrame() {
    if (!canvasEl || !active || useCssFallback || !gl || !glProgram || !uniforms) return;
    if (gl.isContextLost()) {
      useCssFallback = true;
      return;
    }
    const dpr = Math.min(typeof window !== "undefined" ? window.devicePixelRatio || 1 : 1, 1.5);
    const w = Math.max(1, Math.round(viewportWidth * dpr));
    const h = Math.max(1, Math.round(viewportHeight * dpr));
    if (canvasEl.width !== w || canvasEl.height !== h) {
      canvasEl.width = w;
      canvasEl.height = h;
    }

    gl.viewport(0, 0, w, h);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.useProgram(glProgram);

    gl.uniform2f(uniforms.uResolution, viewportWidth, viewportHeight);
    gl.uniform4f(uniforms.uPillBox, pillRect.left, pillRect.top, pillRect.width, pillRect.height);
    gl.uniform4f(
      uniforms.uCardBox,
      proxyCardRect.left,
      proxyCardRect.top,
      proxyCardRect.width,
      proxyCardRect.height
    );
    gl.uniform1f(uniforms.uShowCard, showProxyCard ? 1.0 : 0.0);
    gl.uniform1f(uniforms.uPillOpacity, Math.max(0, Math.min(1, pillOpacity)));
    gl.uniform1f(uniforms.uSilhouetteOpacity, Math.max(0, Math.min(1, silhouetteOpacity)));
    gl.uniform1f(uniforms.uSminK, Math.max(0, sminKPx));
    gl.uniform1f(uniforms.uSquircleR, Math.max(1, squircleRadiusPx));
    gl.uniform1f(uniforms.uTiltRad, (cardTiltZDeg * Math.PI) / 180);

    gl.drawArrays(gl.TRIANGLES, 0, 6);
  }

  $effect(() => {
    void active;
    void showProxyCard;
    void pillOpacity;
    void silhouetteOpacity;
    void pillRect;
    void proxyCardRect;
    void sminKPx;
    void squircleRadiusPx;
    void cardTiltZDeg;
    void viewportWidth;
    void viewportHeight;
    drawFrame();
  });

  onMount(() => {
    const target = canvasEl;
    const onContextLost = (e: Event) => {
      e.preventDefault();
      useCssFallback = true;
      releaseGlResources(false);
    };
    const onContextRestored = () => {
      if (initRenderer()) {
        drawFrame();
      }
    };
    if (target) {
      target.addEventListener("webglcontextlost", onContextLost);
      target.addEventListener("webglcontextrestored", onContextRestored);
    }
    initRenderer();
    drawFrame();
    return () => {
      if (target) {
        target.removeEventListener("webglcontextlost", onContextLost);
        target.removeEventListener("webglcontextrestored", onContextRestored);
      }
    };
  });

  onDestroy(() => {
    releaseGlResources(true);
    if (canvasEl) {
      canvasEl.width = 0;
      canvasEl.height = 0;
    }
  });
</script>

<canvas
  bind:this={canvasEl}
  data-flex-metaball-pass1
  aria-hidden="true"
  class="pointer-events-none fixed inset-0 z-[10] h-full w-full"
  style="display: {active && !useCssFallback ? 'block' : 'none'};"
></canvas>

{#if active && useCssFallback}
  <div
    data-flex-metaball-css-fallback
    aria-hidden="true"
    class="pointer-events-none fixed inset-0 z-[10]"
    style="opacity: {silhouetteOpacity.toFixed(3)};"
  >
    <div
      class="absolute bg-black"
      style="
        left: 0;
        top: 0;
        width: {pillRect.width.toFixed(1)}px;
        height: {pillRect.height.toFixed(1)}px;
        border-radius: 9999px;
        opacity: {showProxyCard ? 1 : pillOpacity.toFixed(3)};
        transform: translate3d({pillRect.left.toFixed(1)}px, {pillRect.top.toFixed(1)}px, 0);
      "
    ></div>
    {#if showProxyCard}
      <div
        class="absolute bg-black"
        style="
          left: 0;
          top: 0;
          width: {proxyCardRect.width.toFixed(1)}px;
          height: {proxyCardRect.height.toFixed(1)}px;
          border-radius: {Math.max(1, squircleRadiusPx).toFixed(1)}px;
          transform: translate3d({proxyCardRect.left.toFixed(1)}px, {proxyCardRect.top.toFixed(1)}px, 0) rotate({cardTiltZDeg.toFixed(2)}deg);
        "
      ></div>
    {/if}
  </div>
{/if}
