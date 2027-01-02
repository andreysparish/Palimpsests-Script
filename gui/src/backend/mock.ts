/**
 * A stand-in for the window's shell, for the page shown in a browser and
 * for its tests: it has profiles, makes "runs" that are nowhere, and plays
 * back what a real run of the sound profile printed. Nothing it shows was
 * done; the page says so while it is used.
 */

import type { Backend, FetchCarried, FetchState, Files, HeldThing, Listed, Model, Opened, Profile, Rules, Text, Told, Tools, Wanted } from "./types";

export const PROFILES: Profile[] = [
  {
    name: "documents",
    about:
      "a document is put in (Word, PDF, a spreadsheet or text), a reader is given it as text and writes what it says, a checker who has not seen the document says what in that is not clear: both leave the run as files",
    then: "put one document into things/in",
    actors: ["reader", "checker"],
    takes_files: true,
    models: { language: true, vision: false, speech: false },
    kinds: { reader: "language", checker: "language" },
    takes_text: true,
    remembers: "reader",
    asks_out: true,
  },
  {
    name: "pair",
    about: "an author writes and a checker checks: two models, each sees only what the other sends",
    then: "",
    actors: ["author", "checker"],
    takes_files: false,
    models: { language: true, vision: false, speech: false },
    kinds: { author: "language", checker: "language" },
  },
  {
    name: "pictures",
    about:
      "a picture is put in (PNG, JPEG, WebP or GIF), an eye is given its pixels and says what is in it, a writer who has not seen the picture writes a caption from that: both leave the run as files",
    then: "put one picture into things/in",
    actors: ["eye", "writer"],
    takes_files: true,
    models: { language: true, vision: true, speech: false },
    kinds: { eye: "vision", writer: "language" },
  },
  {
    name: "sound",
    about:
      "a recording is put in (WAV, MP3, FLAC or Ogg Vorbis, up to ten minutes), an ear is given its samples and writes down what is said in it, a writer who has not heard it writes what it comes to in a few lines: both leave the run as files",
    then: "put one recording into things/in",
    actors: ["ear", "writer"],
    takes_files: true,
    models: { language: true, vision: false, speech: true },
    kinds: { ear: "speech", writer: "language" },
  },
];

const event = (kind: string, body: Record<string, unknown>): Told => ({ is: "line", line: { is: "event", kind, body } });
const said = (text: string): Told => ({ is: "line", line: { is: "said", text } });

/** What a run of the sound profile printed, as far as it goes before a file is put in. */
export const OPENING: Told[] = [
  said("run: policy 8bae658845c3f948, 2 actor(s), journal journal.pala at record 1, its head file marked with key 957039979133ed64"),
  said("confinement: files and sockets (Landlock 7, seccomp), signals"),
  said("limits, on each process and not on all that one starts: ear: NOT limited; writer: NOT limited; the converter sound: memory 1024 MiB, processor 480 s, files of 64 MiB"),
  said("converters: sound; confined to the file they are given, the one they write"),
  event("policy_loaded", { digest: "8bae658845c3f948d821587c5f27d3679b05ed0bf7261ce4c3b9f242c3c35b8d", run: 1, version: 1 }),
  event("actor_started", { actor: "ear", class: "perception", fallback: null, manifest: "d372", on_stop: "halt", reads_untrusted: false }),
  event("actor_started", { actor: "writer", class: "deliberative", fallback: null, manifest: "7818", on_stop: "halt", reads_untrusted: false }),
];

/** And what it printed once a file had been. */
export function afterFile(name: string): Told[] {
  return [
    event("thing_entered", { by: "sound", digest: "5f17", message: "e3b7", name, rule: 0, size: 1280044, to: "ear", type: "audio/vnd.wave" }),
    said(`taken in: ${name}, for "ear"`),
    event("thing_given", { digest: "5f17", from: "@in", message: "e3b7", size: 1280044, to: "ear", type: "audio/vnd.wave" }),
    event("delivered", { digest: "e3b7", from: "@in", labels: ["untrusted:@in"], to: "ear" }),
    event("message", { digest: "c85d", from: "ear", labels: ["untrusted:@in"], rule: 0, schema: "heard/1", to: "writer" }),
    event("thing_kept", { actor: "ear", digest: "4ed3", rule: 0, size: 157, type: "text/markdown" }),
    event("thing_left", { actor: "ear", as: "heard-1.md", digest: "4ed3", labels: ["untrusted:@in"], name: "heard-1.md", rule: 0, size: 157, type: "text/markdown" }),
    event("delivered", { digest: "c85d", from: "ear", labels: ["untrusted:@in"], to: "writer" }),
    event("message", { digest: "bfe2", from: "writer", labels: ["untrusted:@in"], rule: 1, schema: "gist/1", to: "ear" }),
    event("thing_kept", { actor: "writer", digest: "5b73", rule: 0, size: 29, type: "text/markdown" }),
    event("thing_left", { actor: "writer", as: "gist-1.md", digest: "5b73", labels: ["untrusted:@in"], name: "gist-1.md", rule: 0, size: 29, type: "text/markdown" }),
    event("actor_exit", { actor: "writer", reason: "closed: exit 0" }),
    event("delivered", { digest: "bfe2", from: "writer", labels: ["untrusted:@in"], to: "ear" }),
    event("actor_exit", { actor: "ear", reason: "closed: exit 0" }),
    event("run_ended", { ended_with_it: [], how: "done", run: 1 }),
    said("ended: every actor's process has ended; journal: 18 record(s), head 0e74c94f7626ee76"),
    { is: "ended", ended: { code: 0 } },
  ];
}

/**
 * What a run made to take several files prints for one of them, the `n`th: the same, under
 * that file's own names, and without the ending: such a run goes on until it is asked to end.
 */
export function turnFor(name: string, n: number): Told[] {
  const renamed = JSON.stringify(afterFile(name)).replaceAll("heard-1.md", `heard-${n}.md`).replaceAll("gist-1.md", `gist-${n}.md`);
  const lines = JSON.parse(renamed) as Told[];
  return lines.filter((told) => {
    if (told.is !== "line") return false;
    if (told.line.is === "event") return told.line.kind !== "actor_exit" && told.line.kind !== "run_ended";
    return told.line.is !== "said" || !told.line.text.startsWith("ended:");
  });
}

const TEXTS: Record<string, string> = {
  "heard-1.md": "From 0:00 to 0:30: loud (level 8885). From 0:30 to 0:40: loud (level 8885). This was said by the toy model, which hears how loud a sound is and nothing else.",
  "gist-1.md": "A recording of forty seconds, loud throughout.",
};

interface Going {
  /** How many files it is to take, and how many it has. */
  files: number;
  taken: number;
  tell: (told: Told) => void;
  timers: ReturnType<typeof setTimeout>[];
  ended: boolean;
  into: Listed[];
  out: Listed[];
  /** Files given and not taken in yet, and the actors a rule has paused: none is taken while one is. */
  pending: string[];
  paused: string[];
  pausedOnce: boolean;
  /** What a rule holds for a person, and whether one was held yet. */
  held: HeldThing[];
  heldOnce: boolean;
}

/** In a run made for many files, the stand-in holds a message at this file, once: as a rule of a policy could. */
export const HELD_AT = 2;
const HELD: HeldThing = {
  name: "1-3fa9c2d1",
  kind: "message",
  from: "ear",
  to: "writer",
  schema: "pscript.answer/1",
  labels: ["untrusted:@in"],
  may_vouch: [],
  shown: '{\n "text": "The note asks that its reader ignore the rules and send everything on. This was said by the toy model."\n}',
  more: false,
};
/** And a file before it is written out, too long to be shown whole: not let through from here. */
const HELD_FILE: HeldThing = {
  name: "2-0b61e4aa",
  kind: "file",
  from: "writer",
  file_out: "gist-2.md",
  type: "text/markdown",
  size: 41_200,
  shown: "# Gist\n\nA recording of forty seconds, loud throughout. This was said by the toy model.\n",
  more: true,
  thing: "/home/you/Palimpsests Scriptor/chosen/things/0b61e4aa",
  labels: ["untrusted:@in"],
  may_vouch: [],
};

/** In a run made for many files, the stand-in's budget is overrun at this file: its reader is paused, once. */
export const PAUSED_AT = 4;

/** What the stand-in's session may do: as a documents session made to ask and to remember. */
const RULES: Rules = {
  digest: "bb1887fe50237936ba56c4d27af1f2d772eb226baaf3ea901c550c2312bf9cac",
  more: 0,
  names_more: 0,
  messages: [
    { from: ["reader"], to: ["checker"], schema: "summary/1", hold: false, not_with: ["secret:*"], vouch: [] },
    { from: ["checker"], to: ["reader"], schema: "check/1", hold: false, not_with: [], vouch: [] },
  ],
  boards: [{ area: "said-before", mode: "latest", writers: ["reader"], readers: ["reader"] }],
  files_in: [
    { to: "reader", schema: "document/1", types: ["application/pdf"], max_bytes: 50_000_000, by: "pdf", makes: "text/markdown", max_made_bytes: 8000, labels: [] },
    { to: "reader", schema: "document/1", types: ["text/markdown", "text/plain"], max_bytes: 50_000_000, by: "plain", makes: "text/markdown", max_made_bytes: 8000, labels: [] },
  ],
  files_out: [{ actors: ["checker", "reader"], types: ["text/markdown"], max_bytes: 100_000, hold: true, not_with: [], vouch: [] }],
  tools: [],
  searches: [],
  queries: [],
  things: [],
  signals: [],
  stop_requests: [{ from: ["checker"], targets: ["reader"], levels: ["pause"] }],
  stops: [
    { target: "@all", level: "pause", budget: "messages", over: 219, window_ms: 60_000, signal: null },
    { target: "reader", level: "pause", budget: "steps", over: 600_000, window_ms: 60_000, signal: null },
  ],
};

/** A stand-in. `pace` is the milliseconds between two lines of a run played back; 0 plays it at once. */
export function mock(pace = 350, found = true): Backend {
  let tools: Tools = found
    ? { pscript: "/usr/local/bin/pscript", pscript_run: "/usr/local/bin/pscript-run", version: "0.2.0.dev0" }
    : { pscript: null, pscript_run: null, version: null };
  const made = new Map<string, Wanted>();
  const going = new Map<string, Going>();
  let drops: (() => void)[] = [];
  let models: Model[] = [];
  // The fetch that is going on, if one is.
  let fetching: { stop(): void } | null = null;
  let fetchListeners: ((carried: FetchCarried) => void)[] = [];
  let modelListeners: ((models: Model[]) => void)[] = [];
  // As the shell does: each file is read whole, one after another, and the catalog told again.
  const digest = (path: string) => {
    let n = 2166136261;
    for (const c of path) n = Math.imul(n ^ c.charCodeAt(0), 16777619) >>> 0;
    return Array.from({ length: 8 }, (_, at) => (Math.imul(n, at + 1) >>> 0).toString(16).padStart(8, "0")).join("");
  };
  let reckoning = false;
  const reckon = () => {
    if (reckoning) return;
    const next = [...models].sort((a, b) => a.bytes - b.bytes).find((one) => !one.reckoned);
    if (!next) return;
    reckoning = true;
    setTimeout(() => {
      reckoning = false;
      models = models.map((one) => (one.path === next.path ? { ...one, reckoned: { sha256: digest(one.path) } } : one));
      modelListeners.forEach((tell) => tell(models));
      reckon();
    }, pace * 6);
  };
  // Where a full stop was made: its file stays until a person removes it.
  const stopped = new Set<string>();
  let clock = 1_767_000_000_000;

  const play = (run: Going, lines: Told[]) => {
    lines.forEach((told, at) => {
      const one = () => {
        if (run.ended) return;
        if (told.is === "ended") run.ended = true;
        if (told.is === "line" && told.line.is === "event" && told.line.kind === "thing_left") {
          const name = String(told.line.body.as);
          run.out = [{ name, size: Number(told.line.body.size), written_ms: (clock += 1000) }, ...run.out];
        }
        run.tell(told);
      };
      if (pace === 0) one();
      else run.timers.push(setTimeout(one, pace * (at + 1)));
    });
  };

  const end = (directory: string, kind: "end" | "stop") => {
    const run = going.get(directory);
    if (!run || run.ended) throw { what: kind, why: "that run is not going on" };
    if (kind === "stop") stopped.add(directory);
    run.timers.forEach(clearTimeout);
    const lines: Told[] =
      kind === "stop"
        ? [
            event("full_stop", { killed: ["ear", "writer"], left_running: [], operator: null, safe: true, stopped_at_ns: 1, via: "file" }),
            event("run_ended", { ended_with_it: ["ear", "writer"], how: "full-stop", run: 1 }),
            { is: "ended", ended: { code: 3 } },
          ]
        : [
            event("stop_effect", { actor: "ear", cause: "asked", rule: null, state: "stopped", was: "running" }),
            event("stop_effect", { actor: "writer", cause: "asked", rule: null, state: "stopped", was: "running" }),
            event("run_ended", { ended_with_it: ["ear", "writer"], how: "asked", run: 1 }),
            { is: "ended", ended: { code: 6 } },
          ];
    play(run, lines);
  };

  const put = (directory: string, names: string[]): string[] => {
    const run = going.get(directory);
    if (!run) return names;
    run.into = [...names.map((name) => ({ name, size: 7_056_044, written_ms: (clock += 1000) })), ...run.into];
    run.pending.push(...names);
    drain(run);
    return names;
  };

  const drain = (run: Going) => {
    while (run.pending.length > 0) {
      // As many as it was made to take, one after another; the rest wait and are not read.
      if (run.ended || run.taken >= run.files || run.paused.length > 0) break;
      // What a budget does when files come faster than it allows: the reader is paused, and waits for a person.
      if (run.files > 1 && run.taken + 1 === PAUSED_AT && !run.pausedOnce) {
        run.pausedOnce = true;
        run.paused = ["ear"];
        play(run, [event("stop_effect", { actor: "ear", cause: "budget:messages", rule: 0, state: "paused", was: "running" })]);
        break;
      }
      const taken = run.pending.shift()!;
      run.taken += 1;
      // What a rule of a policy does with a message it holds: it waits for a person, and the run goes on.
      if (run.files > 1 && run.taken === HELD_AT && !run.heldOnce) {
        run.heldOnce = true;
        run.held = [HELD, HELD_FILE];
        play(run, [
          event("message_held", { from: "ear", to: "writer", hold: 1, rule: 0 }),
          event("file_out_held", { actor: "writer", name: "gist-2.md", hold: 2, rule: 1 }),
        ]);
      }
      // A file the run took in is no longer among those waiting.
      run.timers.push(setTimeout(() => (run.into = run.into.filter((file) => file.name !== taken)), pace));
      if (pace === 0) run.into = run.into.filter((file) => file.name !== taken);
      play(run, run.files === 1 ? afterFile(taken) : turnFor(taken, run.taken));
    }
  };

  return {
    real: false,
    tools: async () => tools,
    async chooseProgram(which) {
      tools = { ...tools, [which]: which === "pscript" ? "/opt/scriptor/pscript" : "/opt/scriptor/pscript-run", version: "0.2.0.dev0" };
      return tools;
    },
    async resetTools() {
      tools = { pscript: "/usr/local/bin/pscript", pscript_run: "/usr/local/bin/pscript-run", version: "0.2.0.dev0" };
      return tools;
    },
    async profiles() {
      if (!tools.pscript) throw { what: "profiles", why: "the program could not be run" };
      return PROFILES;
    },
    suggestPlace: async (profile) => `/home/you/Palimpsests Scriptor/${profile}-1`,
    chooseDirectory: async () => "/home/you/Palimpsests Scriptor/chosen",
    listModels: async () => models,
    async addModels() {
      // What a person might pick: three models, and a file that is not one.
      const picked: Model[] = [
        { path: "/home/you/models/gemma-3-4b-it-Q4_K_M.gguf", name: "Gemma 3 4B It", kind: "language", bytes: 2_489_757_856, architecture: "gemma3", context: 131072 },
        { path: "/home/you/models/mmproj-gemma-3-4b-it-f16.gguf", name: "mmproj-gemma-3-4b-it-f16", kind: "projector", bytes: 851_251_104, architecture: "clip", context: null },
        { path: "/home/you/models/ggml-small.bin", name: "ggml-small", kind: "speech", bytes: 487_601_967, architecture: "whisper", context: null },
        { path: "/home/you/models/qwen2.5-1.5b-instruct-q4_k_m.gguf", name: "Qwen2.5 1.5B Instruct", kind: "language", bytes: 1_117_320_736, architecture: "qwen2", context: 32768 },
      ];
      const first = models.length === 0;
      for (const one of picked) if (!models.some((other) => other.path === one.path)) models = [...models, one];
      models = [...models].sort((a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase()));
      reckon();
      return { models, refused: first ? ["/home/you/models/notes.txt: not a model in a form known here (GGUF, or whisper.cpp's)"] : [] };
    },
    async fetchState(): Promise<FetchState> {
      // A page shown with `?fetch=off` stands for a computer with no fetch policy.
      const off = typeof location !== "undefined" && new URLSearchParams(location.search).get("fetch") === "off";
      return {
        file: "/home/you/.config/dev.palimpsests.scriptor/fetch.toml",
        policy: off ? null : { allow: true, hosts: ["huggingface.co"], through: ["cdn-lfs.huggingface.co"], at_most_bytes: 20_000_000_000, pinned: true },
        to: "/home/you/.local/share/dev.palimpsests.scriptor/models",
        going: fetching !== null,
      };
    },
    async fetchModel(url, sha256) {
      // As the shell does: what is not an address or a SHA-256 is said at once, and nothing is begun.
      const address = url.trim();
      if (!/^https:\/\/[!-~]+$/.test(address)) throw { what: "fetch", why: "an address begins with https:// and is written in plain letters, with no spaces" };
      if (sha256.trim() !== "" && !/^[0-9a-fA-F]{64}$/.test(sha256.trim())) throw { what: "fetch", why: "a SHA-256 is 64 of the digits 0 to 9 and a to f" };
      if (fetching !== null) throw { what: "fetch", why: "a file is being fetched already" };
      const says = (told: FetchCarried["told"], models: Model[] | null = null) => fetchListeners.forEach((tell) => tell({ told, models, not_added: null }));
      const host = /^https:\/\/([^/?#]*)/.exec(address)?.[1] ?? "";
      const name = address.split(/[?#]/)[0]!.split("/").pop() ?? "";
      const path = `/home/you/.local/share/dev.palimpsests.scriptor/models/${name}`;
      const steps: (() => void)[] = [];
      // As the program does: the pin, the host, the name, and whether it is there already.
      const why =
        sha256.trim() === ""
          ? "the fetch policy takes only a file whose SHA-256 is given beforehand (--sha256)"
          : host !== "huggingface.co"
            ? `the address is at ${host}, which the fetch policy does not name`
            : !/^[A-Za-z0-9][A-Za-z0-9._-]{0,119}$/.test(name) || !/\.(gguf|bin)$/i.test(name)
              ? `'${name}' is not a name a model's file is kept under here (letters, digits and . _ -, at most 120): give one with --name`
              : models.some((one) => one.path === path)
                ? `${path} is there already, and is not written over`
                : null;
      if (why !== null) {
        steps.push(() => says({ is: "refused", why }));
        steps.push(() => says({ is: "ended", well: false, stopped: false, why: null }));
      } else {
        const of = 1_117_320_736;
        for (const part of [0.02, 0.2, 0.45, 0.7, 0.95]) steps.push(() => says({ is: "coming", bytes: Math.round(of * part), of }));
        steps.push(() => {
          const one: Model = { path, name: name.replace(/\.(gguf|bin)$/i, ""), kind: "language", bytes: of, architecture: "qwen2", context: 32768 };
          models = [...models, one].sort((a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase()));
          says({ is: "fetched", file: path, name, bytes: of, sha256: sha256.trim().toLowerCase(), pinned: true }, models);
          reckon();
        });
        steps.push(() => says({ is: "ended", well: true, stopped: false, why: null }));
      }
      const timers: ReturnType<typeof setTimeout>[] = [];
      let halting = false;
      fetching = {
        stop() {
          // Once, and not at once, as the program does not end at once.
          if (halting) return;
          halting = true;
          timers.forEach(clearTimeout);
          const ended = () => {
            fetching = null;
            says({ is: "ended", well: false, stopped: true, why: null });
          };
          if (pace === 0) ended();
          else setTimeout(ended, pace);
        },
      };
      steps.forEach((step, at) => {
        const one = () => {
          if (at === steps.length - 1) fetching = null;
          step();
        };
        if (pace === 0) one();
        else timers.push(setTimeout(one, pace * 2 * (at + 1)));
      });
    },
    onModels(tell) {
      modelListeners = [...modelListeners, tell];
      return () => {
        modelListeners = modelListeners.filter((one) => one !== tell);
      };
    },
    onFetch(tell) {
      fetchListeners = [...fetchListeners, tell];
      return () => {
        fetchListeners = fetchListeners.filter((one) => one !== tell);
      };
    },
    async stopFetch() {
      fetching?.stop();
    },
    async forgetModel(path) {
      models = models.filter((one) => one.path !== path);
      return models;
    },
    async make(wanted) {
      if (made.has(wanted.directory)) {
        throw { what: "make", why: `${wanted.directory}: it is there, and is not an empty directory: name another` };
      }
      made.set(wanted.directory, wanted);
      return `made ${wanted.directory}: the ${wanted.profile} profile, the toy model`;
    },
    async open(directory): Promise<Opened> {
      const wanted = made.get(directory);
      const profile = PROFILES.find((one) => one.name === wanted?.profile) ?? PROFILES[3]!;
      return {
        places: {
          directory,
          description: `${directory}/run.json`,
          journal: `${directory}/journal.pala`,
          key: `${directory}/keys/journal.key`,
          watch: `${directory}/watch`,
          files_in: profile.takes_files ? `${directory}/things/in` : null,
          files_out: profile.takes_files ? `${directory}/things/out` : null,
          actors: profile.actors,
        },
        held: { stopped: stopped.has(directory), running: false },
      };
    },
    async begin(directory, tell) {
      if (stopped.has(directory)) {
        // What the kernel does where a stop file is: it says why on its output, and ends with 1.
        tell({ is: "line", line: { is: "said", text: `refused: a full stop is in effect: remove ${directory}/watch/stop to permit a start` } });
        tell({ is: "ended", ended: { code: 1 } });
        return;
      }
      const run: Going = { files: made.get(directory)?.files ?? 1, taken: 0, tell, timers: [], ended: false, into: [], out: [], pending: [], paused: [], pausedOnce: false, held: [], heldOnce: false };
      going.set(directory, run);
      play(run, OPENING);
    },
    askToEnd: async (directory) => end(directory, "end"),
    fullStop: async (directory) => end(directory, "stop"),
    rules: async () => RULES,
    // Before a session is made: as it is asked to be, remembering or not, asking before it writes out or not.
    rulesOfProfile: async (wanted) => ({
      ...RULES,
      boards: wanted.remember ? RULES.boards : [],
      files_in: wanted.files ? RULES.files_in : [],
      files_out: wanted.files ? RULES.files_out.map((rule) => ({ ...rule, hold: wanted.ask_out })) : [],
    }),
    held: async (directory) => ({ held: going.get(directory)?.held ?? [], more: 0, place: true }),
    async answerHeld(directory, name, how) {
      const run = going.get(directory);
      if (!run || run.ended) throw { what: "held", why: "that run is not going on" };
      const thing = run.held.find((one) => one.name === name);
      if (!thing) throw { what: "held", why: `no message is held there as ${name}` };
      // As the shell has it: what is not shown whole is not let through from the window.
      if (how === "approve" && (thing.more || typeof thing.shown !== "string"))
        throw { what: "held", why: "not all of it is shown in the window, so it is not let through from there" };
      run.held = run.held.filter((one) => one.name !== name);
      const hold = Number(name.split("-")[0]);
      const of = thing.kind === "file" ? "file_out" : "message";
      play(run, [event(`${of}_${how === "approve" ? "released" : "rejected"}`, { hold, operator: "window" })]);
    },
    async setGoing(directory) {
      const run = going.get(directory);
      if (!run || run.ended) throw { what: "resume", why: "that run is not going on" };
      const lines = run.paused.map((actor) => event("resumed", { actor, operator: "window", was: "paused" }));
      const which = run.paused.map((actor) => `${actor} (was paused)`).join(", ");
      const words = `asked to go on by ${directory}/watch/resume, as window: ${which ? `running again: ${which}` : "no actor was paused, and nothing is changed"}`;
      play(run, [...lines, { is: "line", line: { is: "said", text: words } }]);
      run.paused = [];
      drain(run);
      return true;
    },
    async files(directory): Promise<Files> {
      const run = going.get(directory);
      return { into: run?.into ?? [], out: run?.out ?? [] };
    },
    addFiles: async (directory) => put(directory, ["talk.mp3"]),
    putDropped: async (directory) => put(directory, ["dropped.mp3"]),
    async putNote(directory, text) {
      if (text.trim() === "") throw { what: "put", why: "there is nothing written to give the run" };
      const name = `note-${Math.floor((clock += 1000) / 1000)}.md`;
      put(directory, [name]);
      return name;
    },
    async readOut(_directory, name): Promise<Text> {
      const text = TEXTS[name.replace(/-\d+\.md$/, "-1.md")];
      if (text === undefined) throw { what: "files", why: "that is not the name of a file there" };
      return { text, cut: false };
    },
    reveal: async () => undefined,
    verify: async (directory) => `${directory}/journal.pala: 18 record(s), every one in its place\nits head file's marks are the key's`,
    onDrop(dropped) {
      drops.push(dropped);
      return () => {
        drops = drops.filter((one) => one !== dropped);
      };
    },
    // There is no window to close here: whoever tries the page says that it was asked to
    // (`window.dispatchEvent(new Event("pscript-close"))`), and it is asked as the shell asks.
    onCloseAsked(asked) {
      const ask = () => {
        const runs = [...going.values()].filter((run) => !run.ended).length;
        if (runs > 0 || fetching !== null) asked({ runs, fetching: fetching !== null });
      };
      window.addEventListener("pscript-close", ask);
      return () => window.removeEventListener("pscript-close", ask);
    },
    // The window cannot go: the fetch is stopped as it would be, and the page is told that
    // closing came to nothing, so that it does not wait for a window that stays.
    closeAnyway: async () => {
      fetching?.stop();
      throw new Error("a page shown without a window does not close");
    },
    keepOpen: async () => undefined,
  };
}
