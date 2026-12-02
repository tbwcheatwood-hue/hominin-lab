import { describe, expect, it } from "vitest";
import { availableNamed, findPlaced, formatCapacity, formatMa } from "./measurements";

describe("named measurements", () => {
  it("does not invent a chord when a landmark is unplaced", () => {
    const ready = availableNamed([
      { name: "glabella", side: "midline", x: 0, y: 0, z: 0 },
      { name: "inion", side: "midline", x: null, y: null, z: null },
    ]);
    expect(ready).toHaveLength(0);
    expect(findPlaced([{ name: "inion", side: "midline", x: null, y: 1, z: 1 }], "inion", "midline")).toBeNull();
  });

  it("measures only a placed pair", () => {
    const ready = availableNamed([
      { name: "glabella", side: "midline", x: 0, y: 0, z: 0 },
      { name: "inion", side: "midline", x: 0, y: 0, z: -100 },
    ]);
    expect(ready).toHaveLength(1);
    expect(ready[0].millimeters).toBeCloseTo(100);
    expect(ready[0].definition.name).toContain("inion");
  });
});

describe("display of uncertainty", () => {
  it("prints ranges and blanks", () => {
    expect(formatMa(6.8, 7.2)).toBe("7.2–6.8 Ma");
    expect(formatMa(null, null)).toBe("Age not stored");
    expect(formatCapacity(null, null, null, "unknown")).toContain("Not stored");
    expect(formatCapacity(510, null, null, "published_estimate")).toContain("510");
  });
});
