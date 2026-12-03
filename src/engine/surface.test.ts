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

  it("finds a closer point in radius 2 even when radius 1 has a farther corner point", () => {
    // source is in cell (0,0,0) with cell=8; point A is in cell (1,1,1) at distance ~27.4;
    // point B is in cell (-2,0,0) at distance 8.2. Radius-1-only search would wrongly pick A.
    const source = new Float32Array([0.1, 0.1, 0.1]);
    const target = new Float32Array([15.9, 15.9, 15.9, -8.1, 0.1, 0.1]);
    const distances = nearestDistances(source, target, 8);
    expect(distances[0]).toBeCloseTo(8.2, 4);
  });

  it("handles an empty target cloud without throwing", () => {
    const source = new Float32Array([1, 2, 3]);
    const target = new Float32Array([]);
    const distances = nearestDistances(source, target, 4);
    expect(distances[0]).toBe(Number.POSITIVE_INFINITY);
  });
});
