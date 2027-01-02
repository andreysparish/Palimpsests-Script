import { describe, expect, it } from "vitest";

import type { Model, Profile } from "../backend/types";
import { askedOf, fitting, picked, slotsOf, wantedOf } from "./slots";

const model = (path: string, kind: Model["kind"]): Model => ({ path, name: path, kind, bytes: 1, architecture: null, context: null });
const CATALOG = [model("/m/w1.gguf", "language"), model("/m/w2.gguf", "language"), model("/m/p.gguf", "projector"), model("/m/s.bin", "speech"), model("/m/e.gguf", "embedder")];

const profile = (name: string, kinds: Record<string, string> | undefined, models: Profile["models"]): Profile => ({
  name,
  about: "",
  then: "",
  actors: kinds ? Object.keys(kinds) : ["a", "b"],
  takes_files: false,
  models,
  kinds,
});
const PAIR = profile("pair", { author: "language", checker: "language" }, { language: true, vision: false, speech: false });
const PICTURES = profile("pictures", { eye: "vision", writer: "language" }, { language: true, vision: true, speech: false });
const SOUND = profile("sound", { ear: "speech", writer: "language" }, { language: true, vision: false, speech: true });

describe("the places of a run that models are put into", () => {
  it("has one for each actor that writes, two for one that looks, one for one that listens", () => {
    expect(slotsOf(PAIR).map((slot) => [slot.key, slot.label, slot.takes])).toEqual([
      ["actor:author", "writes", "language"],
      ["actor:checker", "writes", "language"],
    ]);
    expect(slotsOf(PICTURES).map((slot) => slot.key)).toEqual(["vision", "mmproj", "actor:writer"]);
    expect(slotsOf(SOUND).map((slot) => [slot.key, slot.actor])).toEqual([
      ["speech", "ear"],
      ["actor:writer", "writer"],
    ]);
    // A model fits a place by what it is, as its file says.
    const [looks, projector] = slotsOf(PICTURES);
    expect(fitting(looks!, CATALOG).map((one) => one.path)).toEqual(["/m/w1.gguf", "/m/w2.gguf"]);
    expect(fitting(projector!, CATALOG).map((one) => one.path)).toEqual(["/m/p.gguf"]);
    expect(fitting(slotsOf(SOUND)[0]!, CATALOG).map((one) => one.path)).toEqual(["/m/s.bin"]);
  });

  it("falls back to one model for all that write when the profile does not say who is given what", () => {
    const old = profile("pictures", undefined, { language: true, vision: true, speech: true });
    expect(slotsOf(old).map((slot) => slot.key)).toEqual(["vision", "mmproj", "speech", "*"]);
    const wanted = wantedOf(old, "/r", { "*": "/m/w1.gguf" }, CATALOG);
    expect(wanted).toMatchObject({ model: "/m/w1.gguf", models_for: {} });
  });

  it("asks for each actor's own model, and for nothing that is not in the catalog or does not fit", () => {
    expect(wantedOf(null, "/r", {}, CATALOG)).toEqual({ problem: "new.problem.profile" });
    expect(wantedOf(PAIR, "  ", {}, CATALOG)).toEqual({ problem: "new.problem.place" });
    expect(wantedOf(PAIR, " /r ", {}, CATALOG)).toEqual({
      directory: "/r",
      profile: "pair",
      model: null,
      vision_model: null,
      mmproj: null,
      speech_model: null,
      n_ctx: null,
      models_for: {},
      files: null,
      remember: null, ask_out: false,
    });
    // A run that takes files is made to take many, one after another.
    expect(wantedOf({ ...SOUND, takes_files: true }, "/r", {}, CATALOG)).toMatchObject({ files: 200 });
    // It remembers only if the person says so, and only where an actor can be given what was said before.
    const talks = { ...PAIR, takes_files: true, remembers: "author" };
    expect(wantedOf(talks, "/r", {}, CATALOG)).toMatchObject({ files: 200, remember: null, ask_out: false });
    expect(wantedOf(talks, "/r", {}, CATALOG, true)).toMatchObject({ files: 200, remember: 6 });
    expect(wantedOf({ ...talks, remembers: null }, "/r", {}, CATALOG, true)).toMatchObject({ remember: null, ask_out: false });
    expect(wantedOf({ ...SOUND, takes_files: true }, "/r", {}, CATALOG, true)).toMatchObject({ remember: null, ask_out: false });
    // It asks before it writes out only if the person says so, and only where files are written out.
    const writes = { ...talks, asks_out: true };
    expect(wantedOf(writes, "/r", {}, CATALOG)).toMatchObject({ ask_out: false });
    expect(wantedOf(writes, "/r", {}, CATALOG, false, true)).toMatchObject({ files: 200, ask_out: true, remember: null });
    expect(wantedOf(talks, "/r", {}, CATALOG, false, true)).toMatchObject({ ask_out: false });
    expect(wantedOf({ ...writes, takes_files: false }, "/r", {}, CATALOG, false, true)).toMatchObject({ ask_out: false });
    // What its policy hangs on is the same where its rules are asked for before it is made.
    expect(askedOf(writes, true, true)).toEqual({ profile: writes.name, files: 200, remember: 6, ask_out: true });
    const made = wantedOf(writes, "/r", {}, CATALOG, true, true);
    expect(made).toMatchObject(askedOf(writes, true, true));
    expect(askedOf(PAIR, true, true)).toEqual({ profile: PAIR.name, files: null, remember: null, ask_out: false });
    // A run of one file has nothing said before it.
    expect(wantedOf({ ...talks, takes_files: false }, "/r", {}, CATALOG, true)).toMatchObject({ files: null, remember: null, ask_out: false });
    const two = wantedOf(PAIR, "/r", { "actor:author": "/m/w1.gguf", "actor:checker": "/m/w2.gguf" }, CATALOG);
    expect(two).toMatchObject({ model: null, models_for: { author: "/m/w1.gguf", checker: "/m/w2.gguf" } });
    // One that was taken out of the catalog, one of the wrong kind, and one for a place the profile has not.
    const stale = wantedOf(PAIR, "/r", { "actor:author": "/m/gone.gguf", "actor:checker": "/m/s.bin", speech: "/m/s.bin" }, CATALOG);
    expect(stale).toMatchObject({ models_for: {}, speech_model: null });
    // A model that takes pictures is its two files, or neither.
    expect(wantedOf(PICTURES, "/r", { vision: "/m/w1.gguf" }, CATALOG)).toEqual({ problem: "new.problem.vision_pair" });
    expect(wantedOf(PICTURES, "/r", { mmproj: "/m/p.gguf" }, CATALOG)).toEqual({ problem: "new.problem.vision_pair" });
    const sees = wantedOf(PICTURES, "/r", { vision: "/m/w1.gguf", mmproj: "/m/p.gguf", "actor:writer": "/m/w2.gguf" }, CATALOG);
    expect(sees).toMatchObject({ vision_model: "/m/w1.gguf", mmproj: "/m/p.gguf", models_for: { writer: "/m/w2.gguf" } });
    expect(wantedOf(SOUND, "/r", { speech: "/m/s.bin" }, CATALOG)).toMatchObject({ speech_model: "/m/s.bin", models_for: {} });
  });

  it("puts the first model that writes into every place for one that has not been chosen for", () => {
    const first = picked(PAIR, {}, "actor:author", "/m/w1.gguf");
    expect(first).toEqual({ "actor:author": "/m/w1.gguf", "actor:checker": "/m/w1.gguf" });
    // A place that was chosen for, even for the toy model, is left as it was chosen.
    expect(picked(PAIR, first, "actor:author", "/m/w2.gguf")).toEqual({ "actor:author": "/m/w2.gguf", "actor:checker": "/m/w1.gguf" });
    expect(picked(PAIR, { "actor:checker": null }, "actor:author", "/m/w1.gguf")).toEqual({ "actor:author": "/m/w1.gguf", "actor:checker": null });
    expect(picked(PAIR, {}, "actor:author", null)).toEqual({ "actor:author": null });
    // A model that listens is for its own place only.
    expect(picked(SOUND, {}, "speech", "/m/s.bin")).toEqual({ speech: "/m/s.bin" });
  });

  it("asks a model to hold no more at once than it says it can", () => {
    const small: Model = { ...model("/m/small.gguf", "language"), context: 2048 };
    const large: Model = { ...model("/m/large.gguf", "language"), context: 131072 };
    const both = [small, large];
    expect(wantedOf(PAIR, "/r", { "actor:author": "/m/large.gguf" }, both)).toMatchObject({ n_ctx: null });
    expect(wantedOf(PAIR, "/r", { "actor:author": "/m/large.gguf", "actor:checker": "/m/small.gguf" }, both)).toMatchObject({ n_ctx: 2048 });
    expect(wantedOf(PAIR, "/r", { "actor:author": "/m/small.gguf" }, [{ ...small, context: 64 }])).toMatchObject({ n_ctx: 256 });
  });
});
