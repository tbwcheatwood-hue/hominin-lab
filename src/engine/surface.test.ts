import { describe, expect, it } from "vitest";
import { nearestDistances } from "./surface";

describe("nearest-point distances", () => {
  it("measures a known offset", () => {
    const source = new Float32Array([0, 0, 0, 10, 0, 0]);
    const target = new Float32Array([0, 2, 0, 10, 0, 5]);
    const distances = nearestDistances(source, target, 4);
    expect(distances[0]).toBeCloseTo(2);
    expect(distances[1]).toBeCloseTo(5);
  });
});
