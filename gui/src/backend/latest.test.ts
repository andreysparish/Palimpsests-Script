import { describe, expect, it } from "vitest";

import { latest } from "./latest";
import type { Model } from "./types";

const model = (name: string, sha256?: string): Model => ({
  path: `/m/${name}.gguf`,
  name,
  kind: "language",
  bytes: 1,
  architecture: null,
  context: null,
  reckoned: sha256 ? { sha256 } : null,
});

describe("the catalog as last told", () => {
  it("is the state with the highest number, in whatever order they come", () => {
    const kept = latest();
    expect(kept.heard({ rev: 3, models: [model("a")] })).toEqual({ models: [model("a")], news: true });
    // News that a file was read whole, and then the answer to an earlier asking: the answer does not undo the news.
    const known = [model("a", "ab".repeat(32))];
    expect(kept.heard({ rev: 5, models: known })).toEqual({ models: known, news: true });
    expect(kept.heard({ rev: 4, models: [model("a")] })).toEqual({ models: known, news: false });
    // A model was taken out, and news from before that comes after: it does not come back.
    expect(kept.heard({ rev: 7, models: [] })).toEqual({ models: [], news: true });
    expect(kept.heard({ rev: 6, models: known })).toEqual({ models: [], news: false });
    // The same state told twice is not news the second time.
    expect(kept.heard({ rev: 7, models: [] }).news).toBe(false);
  });
});
