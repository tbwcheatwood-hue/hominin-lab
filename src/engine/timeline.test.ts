import { describe, expect, it } from "vitest";
import { periodAt, spanWidth } from "./timeline";

describe("timeline scale", () => {
  it("places older dates to the left", () => {
    const old = spanWidth({ minMa: 6.8, maxMa: 7.2 }, 0, 8);
    const young = spanWidth({ minMa: 0.04, maxMa: 0.07 }, 0, 8);
    expect(old && young && old.left < young.left).toBe(true);
  });

  it("hides a span with no stored bounds", () => {
    expect(spanWidth({ minMa: null, maxMa: 3 }, 0, 8)).toBeNull();
  });

  it("names the enclosing period", () => {
    const periods = [
      { name: "Pliocene", minMa: 2.58, maxMa: 5.333, parentId: null },
      { name: "Pleistocene", minMa: 0.0117, maxMa: 2.58, parentId: null },
    ];
    expect(periodAt(periods, 3.2)).toEqual(["Pliocene"]);
  });
});
