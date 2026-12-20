import { describe, expect, it } from "vitest";
import { edgeStep } from "../lib/dragScroll";

describe("edge scrolling while dragging", () => {
  it("scrolls up near the top, down near the bottom, and not in between", () => {
    expect(edgeStep(400, 100, 900)).toBe(0);
    expect(edgeStep(150, 100, 900)).toBeLessThan(0);
    expect(edgeStep(860, 100, 900)).toBeGreaterThan(0);
  });

  it("goes faster closer to the edge, up to a limit", () => {
    expect(Math.abs(edgeStep(110, 100, 900))).toBeGreaterThan(Math.abs(edgeStep(170, 100, 900)));
    expect(edgeStep(0, 100, 900)).toBe(-20);
    expect(edgeStep(2000, 100, 900)).toBe(20);
  });
});
