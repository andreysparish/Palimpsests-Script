import { describe, expect, it } from "vitest";

import { OPENING, PAUSED_AT, afterFile, mock, turnFor } from "../backend/mock";
import type { FetchCarried, Wanted } from "../backend/types";
import { percent } from "../ui/Fetch";
import type { Told } from "../backend/types";
import { KEPT_AT_MOST, after, asked, endedWell, fresh, sentence, type Run } from "./state";

const play = (lines: Told[], from: Run = fresh("starting")): Run => lines.reduce((run, told, at) => after(run, told, at), from);
const event = (kind: string, body: Record<string, unknown>): Told => ({ is: "line", line: { is: "event", kind, body } });
const said = (text: string): Told => ({ is: "line", line: { is: "said", text } });

const WANTED: Wanted = {
  directory: "/runs/many",
  profile: "sound",
  model: null,
  vision_model: null,
  mmproj: null,
  speech_model: null,
  n_ctx: null,
  models_for: {},
  files: 200,
  remember: null, ask_out: false,
};

describe("a run as the page shows it", () => {
  it("is what the run told, in its order", () => {
    const run = play([...OPENING, ...afterFile("talk.mp3")]);
    expect(run.status).toBe("ended");
    expect(run.code).toBe(0);
    expect(run.how).toBe("done");
    expect(run.actors.map((actor) => [actor.id, actor.cls, actor.state, actor.sent])).toEqual([
      ["ear", "perception", "ended", 1],
      ["writer", "deliberative", "ended", 1],
    ]);
    expect(run.messages).toBe(2);
    expect(run.writtenOut).toBe(2);
    expect(run.takenIn).toEqual(["talk.mp3"]);
    // What the person gave is told as theirs, where it came among what happened.
    expect(run.timeline.filter((entry) => entry.tone === "mine").map((entry) => [entry.key, entry.params.name])).toEqual([["said.taken_in", "talk.mp3"]]);
    expect(run.denied + run.waiting).toBe(0);
    // What it said of itself before its first record is kept apart from how it went.
    expect(run.about).toHaveLength(4);
    expect(run.about[1]).toContain("Landlock");
    const kinds = run.timeline.map((entry) => entry.kind);
    expect(kinds.slice(0, 3)).toEqual(["policy_loaded", "actor_started", "actor_started"]);
    expect(kinds.at(-2)).toBe("run_ended");
    // The last thing said, after the last record, is kept in the timeline as words.
    expect(run.timeline.at(-1)).toMatchObject({ key: "said.words", kind: null, tone: "quiet" });
    // Each entry keeps the record as it was printed, and its number rises by one.
    expect(run.timeline[1]!.raw.startsWith('actor_started {"actor":"ear"')).toBe(true);
    expect(run.timeline.map((entry) => entry.id)).toEqual(run.timeline.map((_, at) => at + 1));
  });

  it("goes from starting to running with the first thing told", () => {
    expect(fresh().status).toBe("ready");
    expect(after(fresh("starting"), OPENING[0]!, 0).status).toBe("running");
    expect(after(fresh("ending"), OPENING[0]!, 0).status).toBe("ending");
    expect(asked(fresh("running")).status).toBe("ending");
    expect(asked(fresh("starting")).status).toBe("ending");
    expect(asked(fresh("ended")).status).toBe("ended");
  });

  it("names a file written out so that it can be opened from its entry", () => {
    const run = play([...OPENING, ...afterFile("talk.mp3")]);
    const left = run.timeline.filter((entry) => entry.kind === "thing_left");
    expect(left.map((entry) => [entry.file, entry.actor, entry.tone])).toEqual([
      ["heard-1.md", "ear", "good"],
      ["gist-1.md", "writer", "good"],
    ]);
    expect(run.timeline.filter((entry) => entry.kind !== "thing_left").every((entry) => entry.file === null)).toBe(true);
  });

  it("counts what was refused and what waits for a person", () => {
    let run = play([
      ...OPENING,
      event("denied", { actor: "ear", what: "send", reason: "no rule" }),
      event("message_held", { from: "ear", to: "writer", hold: 1, schema: "heard/1" }),
      event("file_out_held", { actor: "ear", name: "a.md", hold: 2 }),
    ]);
    expect([run.denied, run.waiting]).toEqual([1, 2]);
    expect(run.timeline.at(-1)).toMatchObject({ tone: "warn", key: "event.file_out_held", params: { name: "a.md", hold: "2" } });
    run = play([event("message_released", { hold: 1, operator: "op" }), event("file_out_rejected", { hold: 2, operator: "op" })], run);
    expect(run.waiting).toBe(0);
    // Never fewer than none, whatever is told.
    expect(play([event("message_rejected", { hold: 9, operator: "op" })], run).waiting).toBe(0);
  });

  it("shows how each actor stands", () => {
    let run = play([...OPENING, event("stop_effect", { actor: "ear", state: "paused", cause: "budget" })]);
    expect(run.actors[0]).toMatchObject({ state: "stopped", reason: "paused" });
    run = play([event("resumed", { actor: "ear" })], run);
    expect(run.actors[0]).toMatchObject({ state: "working", reason: null });
    run = play([event("actor_exit", { actor: "ear", reason: "closed: exit 4" })], run);
    expect(run.actors[0]).toMatchObject({ state: "failed", reason: "closed: exit 4" });
    expect(run.timeline.at(-1)).toMatchObject({ tone: "bad", key: "event.actor_exit" });
    // An actor is started once, however often it is said.
    expect(play([OPENING[5]!], run).actors).toHaveLength(2);
    // Whoever was still working when the run's program ended, ended with it; a failure stays one.
    run = play([{ is: "ended", ended: { code: 5 } }], run);
    expect(run.actors.map((actor) => actor.state)).toEqual(["failed", "ended"]);
  });

  it("marks a full stop, and how the run ended", () => {
    const run = play([
      ...OPENING,
      event("full_stop", { via: "file", killed: ["ear"] }),
      event("run_ended", { how: "full-stop" }),
      { is: "ended", ended: { code: 3 } },
    ]);
    expect([run.fullStop, run.how, run.code]).toEqual([true, "full-stop", 3]);
    expect(run.timeline.at(-2)).toMatchObject({ tone: "bad", key: "event.full_stop" });
    expect(run.timeline.at(-1)).toMatchObject({ tone: "warn", key: "event.run_ended.full_stop" });
    expect(sentence("run_ended", { how: "done" })).toMatchObject({ tone: "good", key: "event.run_ended.done" });
    expect(sentence("run_ended", { how: "asked" })).toMatchObject({ tone: "plain", key: "event.run_ended.asked" });
    expect(sentence("run_ended", { how: "actor-failed" })).toMatchObject({ tone: "warn", key: "event.run_ended.actor_failed" });
    expect(sentence("run_ended", { how: "new" })).toMatchObject({ key: "event.run_ended.other", params: { how: "new" } });
  });

  it("tells a file that was not taken in, with why", () => {
    const run = play([...OPENING, said("not taken in: film.mkv: no rule takes a file of its kind")]);
    expect(run.notTaken).toEqual(["film.mkv: no rule takes a file of its kind"]);
    expect(run.timeline.at(-1)).toMatchObject({ tone: "warn", key: "said.not_taken" });
  });

  it("shows what was said on standard error as a complaint, and nothing for an empty line", () => {
    const run = play([said(""), { is: "line", line: { is: "complaint", text: "" } }, { is: "line", line: { is: "complaint", text: "pscript-run: no" } }]);
    expect(run.timeline).toHaveLength(1);
    expect(run.timeline[0]).toMatchObject({ tone: "bad", key: "said.complaint", params: { words: "pscript-run: no" } });
  });

  it("keeps the last of a long run and no more", () => {
    let run = fresh("running");
    for (let n = 0; n < KEPT_AT_MOST + 3; n++) run = after(run, event("delivered", { from: "a", to: "b" }), n);
    expect(run.timeline).toHaveLength(KEPT_AT_MOST);
    expect(run.timeline[0]!.id).toBe(4);
    expect(run.timeline.at(-1)!.id).toBe(KEPT_AT_MOST + 3);
  });

  it("has a sentence for every kind it knows, and shows the rest by their kind", () => {
    expect(sentence("something_new", { a: 1 })).toMatchObject({ key: "event.other", params: { kind: "something_new" }, tone: "quiet" });
    expect(sentence("actor_exit", { actor: "a", reason: "closed: exit 0" })).toMatchObject({ key: "event.actor_done", tone: "plain" });
    expect(sentence("thing_entered", { name: "a.png", to: "eye", size: 12 }).params).toEqual({ name: "a.png", to: "eye", size: 12 });
    // What is not text in a record is shown as nothing, not as an object.
    expect(sentence("message", { from: { odd: 1 }, to: null, schema: 5 }).params).toEqual({ from: "", to: "", schema: "5" });
    expect(sentence("message_vouched", { hold: 1, operator: "op", labels: ["a", "b"] }).params.labels).toBe("a, b");
  });

  it("says why a run would not begin, where it is looked for first", () => {
    // What the kernel prints where a stop file is in the way, and ends with 1.
    const refused = play([said("refused: a full stop is in effect: remove /r/watch/stop to permit a start"), { is: "ended", ended: { code: 1 } }]);
    expect(refused.refused).toBe("a full stop is in effect: remove /r/watch/stop to permit a start");
    expect(refused.timeline.map((entry) => [entry.key, entry.tone])).toEqual([["said.refused", "bad"]]);
    // A run that ended badly before any record: what it said of itself is shown, not put aside.
    const early = play([said("the journal is /r/journal.pala"), { is: "ended", ended: { code: 101 } }]);
    expect(early.timeline.map((entry) => entry.params.words)).toEqual(["the journal is /r/journal.pala"]);
    const well = play([said("the journal is /r/journal.pala"), { is: "ended", ended: { code: 0 } }]);
    expect(well.timeline).toEqual([]);
  });

  it("counts what waits for a person, however it stops waiting", () => {
    const held = [event("message_held", { from: "a", to: "b", hold: 1 }), event("file_out_held", { actor: "a", name: "n", hold: 2 })];
    expect(play(held).waiting).toBe(2);
    expect(play([...held, event("message_vouched", { hold: 1, operator: "op", labels: ["x"] })]).waiting).toBe(1);
    expect(play([...held, event("message_vouched", { hold: 1 }), event("file_out_vouched", { hold: 2 })]).waiting).toBe(0);
  });

  it("tells an actor that finished from one the kernel ended, and from one that failed", () => {
    const started = [event("actor_started", { actor: "a", class: "c" })];
    const ending = (reason: string) => play([...started, event("actor_exit", { actor: "a", reason })]);
    expect(ending("closed: exit 0").actors[0]!.state).toBe("ended");
    expect(ending("closed: ended by the kernel").actors[0]!.state).toBe("ended");
    expect(ending("closed: ended by the kernel").timeline.at(-1)).toMatchObject({ key: "event.actor_ended", tone: "plain" });
    expect(ending("closed: exit 3").actors[0]!.state).toBe("failed");
    expect(ending("closed: signal 9").timeline.at(-1)).toMatchObject({ key: "event.actor_exit", tone: "bad" });
    // Stopped is stopped; set going again is working; ended when the run was asked to end is no warning.
    const effect = (state: string, cause: string) => play([...started, event("stop_effect", { actor: "a", state, cause })]);
    expect(effect("paused", "rule:r").actors[0]).toMatchObject({ state: "stopped", reason: "paused" });
    expect(effect("paused", "rule:r").timeline.at(-1)!.tone).toBe("warn");
    expect(effect("running", "operator").actors[0]).toMatchObject({ state: "working", reason: null });
    expect(effect("stopped", "operator:end-file").timeline.at(-1)!.tone).toBe("plain");
    // What is refused may be no actor's.
    expect(sentence("denied", { actor: null, what: "w", reason: "r" })).toMatchObject({ key: "event.denied_unnamed", actor: null });
    expect(sentence("denied", { actor: "a", what: "w", reason: "r" })).toMatchObject({ key: "event.denied", actor: "a" });
  });

  it("goes on through several files when the run was made to take them", () => {
    const run = play([...OPENING, ...turnFor("a.mp3", 1), ...turnFor("b.mp3", 2)]);
    expect(run.status).toBe("running");
    expect(run.takenIn).toEqual(["a.mp3", "b.mp3"]);
    // What was given and what came of it, in the order they came.
    const told = run.timeline.filter((entry) => entry.tone === "mine" || entry.file !== null).map((entry) => entry.file ?? entry.params.name);
    expect(told).toEqual(["a.mp3", "heard-1.md", "gist-1.md", "b.mp3", "heard-2.md", "gist-2.md"]);
    expect(run.actors.every((actor) => actor.state === "working")).toBe(true);
  });

  it("stands still when a rule pauses an actor, and goes on when a person lets it", async () => {
    const backend = mock(0);
    await backend.make(WANTED);
    let run = fresh("starting");
    await backend.begin(WANTED.directory, (told) => (run = after(run, told, 0)));
    const names = ["a.md", "b.md", "c.md", "d.md", "e.md"];
    for (const name of names.slice(0, PAUSED_AT + 1)) await backend.putNote(WANTED.directory, name);
    // Three were answered; at the fourth the reader was paused, and nothing more is taken.
    expect(run.takenIn).toHaveLength(PAUSED_AT - 1);
    expect(run.actors.find((actor) => actor.id === "ear")).toMatchObject({ state: "stopped", reason: "paused" });
    expect((await backend.files(WANTED.directory)).into).toHaveLength(2);
    await backend.setGoing(WANTED.directory);
    expect(run.actors.find((actor) => actor.id === "ear")).toMatchObject({ state: "working", reason: null });
    expect(run.timeline.some((entry) => entry.kind === "resumed" && entry.tone === "good")).toBe(true);
    expect(run.takenIn).toHaveLength(PAUSED_AT + 1);
    // Paused once: the budgets were counted afresh.
    await backend.putNote(WANTED.directory, "f.md");
    expect(run.takenIn).toHaveLength(PAUSED_AT + 2);
    // A run that does not go on is not asked.
    await backend.askToEnd(WANTED.directory);
    await expect(backend.setGoing(WANTED.directory)).rejects.toMatchObject({ what: "resume" });
  });

  it("is told a fetch to its end by the stand-in: fetched and in the catalog, refused, or stopped", async () => {
    const backend = mock(0);
    expect((await backend.fetchState()).policy).toMatchObject({ allow: true, pinned: true, hosts: ["huggingface.co"] });
    const told: FetchCarried[] = [];
    const unheard = backend.onFetch((one) => told.push(one));
    const sha = "ab".repeat(32);
    const good = "https://huggingface.co/org/toy/resolve/main/toy-q4.gguf?download=true";
    await backend.fetchModel(good, sha);
    expect(told.map((one) => one.told.is)).toEqual(["coming", "coming", "coming", "coming", "coming", "fetched", "ended"]);
    expect(told.at(-1)!.told).toMatchObject({ well: true, stopped: false });
    expect(told.at(-2)!.models!.map((model) => model.name)).toEqual(["toy-q4"]);
    expect(await backend.listModels()).toHaveLength(1);
    expect((await backend.fetchState()).going).toBe(false);
    // What the program refuses is told as refused, in its words, and nothing is added.
    for (const [url, pin, why] of [
      ["https://evil.test/toy.gguf", sha, "does not name"],
      [good, sha, "there already"],
      ["https://huggingface.co/org/toy/page.html", sha, "not a name"],
      ["https://huggingface.co/a%zz.gguf", sha, "not a name"],
      ["https://huggingface.co/x.gguf", "", "given beforehand"],
    ] as const) {
      told.length = 0;
      await backend.fetchModel(url, pin);
      expect(told.map((one) => one.told.is)).toEqual(["refused", "ended"]);
      expect(told[0]!.told).toMatchObject({ why: expect.stringContaining(why) });
    }
    expect(await backend.listModels()).toHaveLength(1);
    // What is not an address or a SHA-256 begins nothing.
    told.length = 0;
    for (const [url, pin] of [["https://huggingface.co/x.gguf", "abc"], ["http://huggingface.co/x.gguf", sha], ["https://h/a b.gguf", sha], ["--show", sha]] as const) {
      await expect(backend.fetchModel(url, pin)).rejects.toMatchObject({ what: "fetch" });
    }
    expect(told).toEqual([]);
    unheard();
    // Stopped on the way: said so, once, and only then can another be begun.
    const slow = mock(20);
    const heard: FetchCarried[] = [];
    slow.onFetch((one) => heard.push(one));
    await slow.fetchModel("https://huggingface.co/x.gguf", sha);
    await expect(slow.fetchModel("https://huggingface.co/y.gguf", sha)).rejects.toMatchObject({ what: "fetch" });
    expect((await slow.fetchState()).going).toBe(true);
    await slow.stopFetch();
    expect((await slow.fetchState()).going).toBe(true);
    await new Promise((later) => setTimeout(later, 60));
    expect(heard.map((one) => one.told)).toEqual([{ is: "ended", well: false, stopped: true, why: null }]);
    expect((await slow.fetchState()).going).toBe(false);
    expect(await slow.listModels()).toHaveLength(0);
    expect(percent(5, 10)).toBe(50);
    expect(percent(999, 1000)).toBe(99);
    expect(percent(5, null)).toBeNull();
    expect(percent(5, 0)).toBeNull();
    expect(percent(20, 10)).toBe(100);
  });

  it("knows a good ending", () => {
    expect([0, 6].every(endedWell)).toBe(true);
    expect([1, 2, 3, 4, 5, null].some(endedWell)).toBe(false);
  });
});
