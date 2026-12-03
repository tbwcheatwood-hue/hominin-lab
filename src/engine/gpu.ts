export type GraphicsPreset = "low" | "balanced" | "high" | "ultra";

export type GpuReport = {
  webgl: boolean;
  version: string;
  renderer: string | null;
  maxTextureSize: number | null;
  deviceMemoryGb: number | null;
  hardwareConcurrency: number | null;
  suggested: GraphicsPreset;
  note: string;
};

export function suggestPreset(renderer: string | null, webgl2: boolean): GraphicsPreset {
  if (!webgl2) return "low";
  const name = (renderer ?? "").toLowerCase();
  if (name.includes("llvmpipe") || name.includes("swiftshader") || name.includes("softpipe")) return "low";
  return "balanced";
}

export function detectGpu(): GpuReport {
  const canvas = document.createElement("canvas");
  const gl = canvas.getContext("webgl2") ?? canvas.getContext("webgl");
  if (!gl) {
    return {
      webgl: false,
      version: "unavailable",
      renderer: null,
      maxTextureSize: null,
      deviceMemoryGb: deviceMemory(),
      hardwareConcurrency: navigator.hardwareConcurrency ?? null,
      suggested: "low",
      note: "WebGL is unavailable. The library, timeline, references, and notes still work. The 3D viewer does not.",
    };
  }
  const debug = gl.getExtension("WEBGL_debug_renderer_info") as { UNMASKED_RENDERER_WEBGL: number } | null;
  const renderer = debug ? String(gl.getParameter(debug.UNMASKED_RENDERER_WEBGL)) : null;
  const maxTextureSize = Number(gl.getParameter(gl.MAX_TEXTURE_SIZE));
  const webgl2 = typeof WebGL2RenderingContext !== "undefined" && gl instanceof WebGL2RenderingContext;
  const lose = gl.getExtension("WEBGL_lose_context") as { loseContext?: () => void } | null;
  lose?.loseContext?.();
  return {
    webgl: true,
    version: webgl2 ? "WebGL 2" : "WebGL 1",
    renderer,
    maxTextureSize,
    deviceMemoryGb: deviceMemory(),
    hardwareConcurrency: navigator.hardwareConcurrency ?? null,
    suggested: suggestPreset(renderer, webgl2),
    note: renderer
      ? "Renderer string reported by WebGL. Video memory is not exposed and is not estimated."
      : "The browser did not expose a renderer string. Video memory is not estimated.",
  };
}

function deviceMemory(): number | null {
  const value = (navigator as Navigator & { deviceMemory?: number }).deviceMemory;
  return typeof value === "number" ? value : null;
}

export function resolvePreset(raw: unknown): GraphicsPreset {
  if (raw === "low" || raw === "balanced" || raw === "high" || raw === "ultra") return raw;
  return "balanced";
}

export function presetDpr(preset: GraphicsPreset): number {
  if (preset === "low") return 1;
  if (preset === "balanced") return 1.25;
  if (preset === "high") return 1.5;
  return 2;
}

export function resolveDpr(settings?: Record<string, unknown> | null): number {
  return presetDpr(resolvePreset(settings?.graphics));
}
