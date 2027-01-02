import { describe, expect, it } from "vitest";
import { mock } from "../backend/mock";
import type { HeldThing, Told, Wanted } from "../backend/types";
import { shownWhole } from "./Held";

const message: HeldThing = { name: "1-3fa9c2d1", kind: "message", from: "a", to: "b", labels: [], may_vouch: [], shown: "{}", more: false };

describe("what a run holds, in the window", () => {
  it("lets through from the window only a message that is shown whole", () => {
    expect(shownWhole(message)).toBe(true);
    expect(shownWhole({ ...message, more: true })).toBe(false);
    expect(shownWhole({ ...message, shown: null })).toBe(false);
    expect(shownWhole({ ...message, shown: undefined })).toBe(false);
    // A file of text given whole is shown whole; one whose text is not given is not.
    expect(shownWhole({ ...message, kind: "file", file_out: "out.md" })).toBe(true);
    expect(shownWhole({ ...message, kind: "file", file_out: "out.pdf", shown: null, more: true })).toBe(false);
  });

  it("is listed and answered through the backend, each answer said by the run", async () => {
    const backend = mock(0);
    const directory = "/home/you/Palimpsests Scriptor/held-1";
    const wanted: Wanted = { directory, profile: "documents", model: null, vision_model: null, mmproj: null, speech_model: null, n_ctx: null, models_for: {}, files: 200, remember: null, ask_out: false };
    await backend.make(wanted);
    const told: Told[] = [];
    await backend.begin(directory, (one) => told.push(one));
    expect(await backend.held(directory)).toEqual({ held: [], more: 0, place: true });
    // What it may do is said before it is made as it is asked to be, and after.
    const before = await backend.rulesOfProfile({ profile: "documents", files: 200, remember: null, ask_out: true });
    expect([before.boards.length, before.files_out.every((rule) => rule.hold)]).toEqual([0, true]);
    const plain = await backend.rulesOfProfile({ profile: "documents", files: 200, remember: 6, ask_out: false });
    expect([plain.boards.length, plain.files_out.some((rule) => rule.hold)]).toEqual([1, false]);
    expect((await backend.rules(directory)).digest).toHaveLength(64);
    await backend.putNote(directory, "one");
    await backend.putNote(directory, "two");
    const listed = await backend.held(directory);
    expect(listed.held.map((thing) => [thing.name, thing.kind, shownWhole(thing)])).toEqual([
      ["1-3fa9c2d1", "message", true],
      ["2-0b61e4aa", "file", false],
    ]);
    // What is not shown whole is not let through from the window, whatever the page asks.
    await expect(backend.answerHeld(directory, "2-0b61e4aa", "approve")).rejects.toMatchObject({ what: "held" });
    await expect(backend.answerHeld(directory, "9-00000000", "reject")).rejects.toMatchObject({ what: "held" });
    await backend.answerHeld(directory, "1-3fa9c2d1", "approve");
    await backend.answerHeld(directory, "2-0b61e4aa", "reject");
    expect((await backend.held(directory)).held).toEqual([]);
    const kinds = told.flatMap((one) => (one.is === "line" && one.line.is === "event" ? [one.line.kind] : []));
    expect(kinds.filter((kind) => /held|released|rejected/.test(kind))).toEqual(["message_held", "file_out_held", "message_released", "file_out_rejected"]);
  });
});
