import { describe, expect, it } from "vitest";
import { presetDpr, resolveDpr, resolvePreset, suggestPreset } from "./gpu";

describe("graphics preset resolution", () => {
  it("suggests low for software renderers and WebGL 1", () => {
    expect(suggestPreset("llvmpipe (LLVM 17.0)", true)).toBe("low");
    expect(suggestPreset("Google SwiftShader", true)).toBe("low");
    expect(suggestPreset("NVIDIA GeForce", false)).toBe("low");
    expect(suggestPreset("NVIDIA GeForce", true)).toBe("balanced");
  });

  it("keeps unknown or auto preferences on balanced rather than ultra", () => {
    expect(resolvePreset("auto")).toBe("balanced");
    expect(resolvePreset(undefined)).toBe("balanced");
    expect(resolvePreset("invalid")).toBe("balanced");
    expect(resolvePreset("ultra")).toBe("ultra");
    expect(resolveDpr({ graphics: "low" })).toBe(presetDpr("low"));
    expect(resolveDpr({ graphics: "high" })).toBe(presetDpr("high"));
    expect(resolveDpr(null)).toBe(presetDpr("balanced"));
  });
});
