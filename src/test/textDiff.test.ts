import { describe, expect, it } from "vitest";
import { unifiedLines, wordDiff } from "../lib/textDiff";

describe("wordDiff", () => {
  it("marks only the words that changed", () => {
    expect(wordDiff("shows £54 on mobile", "shows £48 on every width")).toEqual([
      { kind: "same", text: "shows " },
      { kind: "del", text: "£54" },
      { kind: "ins", text: "£48" },
      { kind: "same", text: " on " },
      { kind: "del", text: "mobile" },
      { kind: "ins", text: "every width" },
    ]);
  });

  it("handles empty sides", () => {
    expect(wordDiff("", "new text")).toEqual([{ kind: "ins", text: "new text" }]);
    expect(wordDiff("old", "")).toEqual([{ kind: "del", text: "old" }]);
  });
});

describe("unifiedLines", () => {
  it("keeps one line of context and folds the rest", () => {
    const a = ["one", "two", "three", "four", "five"];
    const b = ["one", "two", "three", "FOUR", "five"];
    expect(unifiedLines(a, b)).toEqual([
      { kind: "gap", text: "" },
      { kind: "same", text: "three" },
      { kind: "del", text: "four" },
      { kind: "ins", text: "FOUR" },
      { kind: "same", text: "five" },
    ]);
  });

  it("lists removed lines before added ones", () => {
    expect(unifiedLines(["a", "b"], ["c", "d"]).map((r) => r.kind)).toEqual(["del", "del", "ins", "ins"]);
  });
});
