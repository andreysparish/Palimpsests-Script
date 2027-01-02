/**
 * A run as the page shows it, made from what the run tells, a line at a time.
 *
 * Nothing here is worked out that the run did not say: each entry of the
 * timeline is one line the run printed, read as a sentence, with the line
 * itself kept beside it for whoever wants the record as it was written.
 */

import type { Line, Told } from "../backend/types";

export type Status = "ready" | "starting" | "running" | "ending" | "ended";
/** `mine` is what the person gave the run: it is shown on their side of the page. */
export type Tone = "plain" | "good" | "warn" | "bad" | "quiet" | "mine";

export interface Entry {
  id: number;
  /** When the page was told, in milliseconds: the record's own time is the journal's. */
  at: number;
  tone: Tone;
  /** The sentence's key in the catalogs, and what fills it. */
  key: string;
  params: Record<string, string | number>;
  /** The actor it is about, if it is about one. */
  actor: string | null;
  /** A file written out that this entry names, to be opened from it. */
  file: string | null;
  /** The record as the run printed it. */
  kind: string | null;
  raw: string;
}

export type ActorState = "working" | "stopped" | "ended" | "failed";

export interface Actor {
  id: string;
  cls: string;
  state: ActorState;
  /** What its process ended with, or how it was stopped, in the run's words. */
  reason: string | null;
  /** What set it aside, in the run's words (a budget, a signal, someone's request), while it is set aside. */
  cause: string | null;
  readsUntrusted: boolean;
  sent: number;
}

export interface Run {
  status: Status;
  /** What the run's program ended with; null while it goes, or if the system ended it. */
  code: number | null;
  /** How the run says it ended (`run_ended`'s `how`). */
  how: string | null;
  actors: Actor[];
  timeline: Entry[];
  /** Why the run would not begin, if it said so, in its own words. */
  refused: string | null;
  /** What the run said of itself before its first record: what it is confined by, where it keeps what. */
  about: string[];
  messages: number;
  denied: number;
  /** What waits for a person to let it through or not. */
  waiting: number;
  /** Files that came in, and files that were not taken, with why. */
  takenIn: string[];
  notTaken: string[];
  /** How many times something was written out: the page lists the files again when it changes. */
  writtenOut: number;
  fullStop: boolean;
  /** When the page began it, in milliseconds: for saying how long it has gone on. */
  began: number | null;
  next: number;
}

export function fresh(status: Status = "ready", began: number | null = null): Run {
  return {
    status,
    began,
    code: null,
    how: null,
    actors: [],
    timeline: [],
    about: [],
    refused: null,
    messages: 0,
    denied: 0,
    waiting: 0,
    takenIn: [],
    notTaken: [],
    writtenOut: 0,
    fullStop: false,
    next: 1,
  };
}

/** No more entries than this are kept: the journal has them all, the page the last of them. */
export const KEPT_AT_MOST = 5000;

function text(value: unknown): string {
  if (typeof value === "string") return value;
  if (typeof value === "number" || typeof value === "boolean") return String(value);
  if (Array.isArray(value)) return value.map(text).join(", ");
  return "";
}

function size(value: unknown): number {
  return typeof value === "number" && Number.isFinite(value) ? value : 0;
}

type Read = Pick<Entry, "tone" | "key" | "params" | "actor" | "file">;

/** A record as a sentence. Kinds the page has no sentence for are shown as their kind. */
export function sentence(kind: string, body: Record<string, unknown>): Read {
  const b = (name: string) => text(body[name]);
  const plain = (key: string, params: Record<string, string | number>, actor: string | null = null): Read => ({
    tone: "plain",
    key,
    params,
    actor,
    file: null,
  });
  const toned = (tone: Tone, read: Read): Read => ({ ...read, tone });
  switch (kind) {
    case "policy_loaded":
      return toned("quiet", plain("event.policy_loaded", { digest: b("digest").slice(0, 12) }));
    case "actor_started":
      return plain("event.actor_started", { actor: b("actor"), cls: b("class") }, b("actor"));
    case "message":
      return plain("event.message", { from: b("from"), to: b("to"), schema: b("schema") }, b("from"));
    case "delivered":
      return toned("quiet", plain("event.delivered", { from: b("from"), to: b("to") }, b("to")));
    case "message_held":
      return toned("warn", plain("event.message_held", { from: b("from"), to: b("to"), hold: b("hold") }, b("from")));
    case "message_released":
      return toned("good", plain("event.message_released", { hold: b("hold"), operator: b("operator") }));
    case "message_rejected":
      return toned("warn", plain("event.message_rejected", { hold: b("hold"), operator: b("operator") }));
    case "message_replaced":
      return toned("warn", plain("event.message_replaced", { hold: b("hold"), operator: b("operator") }));
    case "message_vouched":
    case "file_out_vouched":
      return plain("event.vouched", { hold: b("hold"), operator: b("operator"), labels: b("labels") });
    case "denied":
      // What is refused may be no actor's: then the run names none.
      return toned("warn", plain(b("actor") ? "event.denied" : "event.denied_unnamed", { actor: b("actor"), what: b("what"), reason: b("reason") }, b("actor") || null));
    case "thing_entered":
      return plain("event.thing_entered", { name: b("name"), to: b("to"), size: size(body.size) }, b("to"));
    case "thing_given":
      return toned("quiet", plain("event.thing_given", { from: b("from"), to: b("to") }, b("to")));
    case "thing_kept":
      return toned("quiet", plain("event.thing_kept", { actor: b("actor"), type: b("type") }, b("actor")));
    case "thing_dropped":
      return toned("quiet", plain("event.thing_dropped", { actor: b("actor") }, b("actor")));
    case "thing_left":
      return {
        ...toned("good", plain("event.thing_left", { actor: b("actor"), name: b("as") || b("name") }, b("actor"))),
        file: b("as") || b("name") || null,
      };
    case "file_out_held":
      return toned("warn", plain("event.file_out_held", { actor: b("actor"), name: b("name"), hold: b("hold") }, b("actor")));
    case "file_out_released":
      return toned("good", plain("event.file_out_released", { hold: b("hold"), operator: b("operator") }));
    case "file_out_rejected":
      return toned("warn", plain("event.file_out_rejected", { hold: b("hold"), operator: b("operator") }));
    case "search_asked":
      return plain("event.search_asked", { actor: b("actor"), collection: b("collection") }, b("actor"));
    case "search_answered":
      return toned("quiet", plain("event.search_answered", { actor: b("actor"), passages: size(body.passages) }, b("actor")));
    case "search_failed":
      return toned("warn", plain("event.search_failed", { actor: b("actor"), reason: b("reason") }, b("actor")));
    case "tool_call":
      return plain("event.tool_call", { actor: b("actor"), tool: b("tool") }, b("actor"));
    case "tool_result":
      return toned("quiet", plain("event.tool_result", { actor: b("actor") }, b("actor")));
    case "board_patch":
      return plain("event.board_patch", { actor: b("actor"), area: b("area") }, b("actor"));
    case "board_read":
      return toned("quiet", plain("event.board_read", { actor: b("actor"), area: b("area") }, b("actor")));
    case "signal":
      return toned("warn", plain("event.signal", { actor: b("actor"), signal: b("signal") }, b("actor")));
    case "stop_request":
      return toned("warn", plain("event.stop_request", { by: b("by"), target: b("target"), level: b("level") }, b("by")));
    case "stop_refused":
      return toned("warn", plain("event.stop_refused", { by: b("by"), target: b("target"), reason: b("reason") }, b("by")));
    case "stop_effect": {
      // An actor ended because the run was asked to end is the order of things, not a warning.
      const inOrder = b("cause").startsWith("operator:end") || b("state") === "running";
      return toned(inOrder ? "plain" : "warn", plain("event.stop_effect", { actor: b("actor"), state: b("state"), cause: b("cause") }, b("actor")));
    }
    case "resumed":
      return toned("good", plain("event.resumed", { actor: b("actor") }, b("actor")));
    case "full_stop":
      return toned("bad", plain("event.full_stop", { via: b("via") }));
    case "full_stop_reset":
      return plain("event.full_stop_reset", { operator: b("operator") });
    case "journal_recovered":
      return toned("warn", plain("event.journal_recovered", { operator: b("operator") }));
    case "actor_exit": {
      const reason = b("reason");
      const how = exitOf(reason);
      const key = how === "done" ? "event.actor_done" : how === "ended" ? "event.actor_ended" : "event.actor_exit";
      return toned(how === "failed" ? "bad" : "plain", plain(key, { actor: b("actor"), reason }, b("actor")));
    }
    case "run_ended": {
      // The ways a run says it ended; one this page does not know is shown in the run's word.
      const how = b("how");
      const known = ["done", "asked", "actor-failed", "full-stop"].includes(how);
      const key = known ? `event.run_ended.${how.replace("-", "_")}` : "event.run_ended.other";
      const tone: Tone = how === "done" ? "good" : how === "asked" ? "plain" : "warn";
      return toned(tone, plain(key, { how }));
    }
    default:
      return toned("quiet", plain("event.other", { kind }));
  }
}

/**
 * How an actor's process ended, by what the run says of it: it finished, the kernel ended
 * it, or it failed. The kernel counts as failed what ended by itself and not with 0.
 */
export function exitOf(reason: string): "done" | "ended" | "failed" {
  if (reason === "closed: exit 0") return "done";
  if (reason === "closed: ended by the kernel") return "ended";
  return "failed";
}

function actorOf(run: Run, id: string): Actor | undefined {
  return run.actors.find((actor) => actor.id === id);
}

function withActor(run: Run, id: string, change: (actor: Actor) => Actor): Actor[] {
  return run.actors.map((actor) => (actor.id === id ? change(actor) : actor));
}

function entry(run: Run, read: Read, kind: string | null, raw: string, at: number): Run {
  const added: Entry = { id: run.next, at, kind, raw, ...read };
  const timeline = run.timeline.length >= KEPT_AT_MOST ? [...run.timeline.slice(1), added] : [...run.timeline, added];
  return { ...run, timeline, next: run.next + 1 };
}

function event(run: Run, kind: string, body: Record<string, unknown>, at: number): Run {
  const raw = `${kind} ${JSON.stringify(body)}`;
  let next = entry(run, sentence(kind, body), kind, raw, at);
  const id = text(body.actor);
  switch (kind) {
    case "actor_started":
      if (!actorOf(next, id)) {
        const actor: Actor = {
          id,
          cls: text(body.class),
          state: "working",
          reason: null,
          cause: null,
          readsUntrusted: body.reads_untrusted === true,
          sent: 0,
        };
        next = { ...next, actors: [...next.actors, actor] };
      }
      break;
    case "message":
      next = {
        ...next,
        messages: next.messages + 1,
        actors: withActor(next, text(body.from), (actor) => ({ ...actor, sent: actor.sent + 1 })),
      };
      break;
    case "denied":
      next = { ...next, denied: next.denied + 1 };
      break;
    case "message_held":
    case "file_out_held":
      next = { ...next, waiting: next.waiting + 1 };
      break;
    case "message_released":
    case "message_rejected":
    case "message_replaced":
    case "message_vouched":
    case "file_out_released":
    case "file_out_rejected":
    case "file_out_vouched":
      next = { ...next, waiting: Math.max(0, next.waiting - 1) };
      break;
    case "thing_left":
      next = { ...next, writtenOut: next.writtenOut + 1 };
      break;
    case "stop_effect":
      next = {
        ...next,
        actors: withActor(next, id, (actor) =>
          text(body.state) === "running"
            ? { ...actor, state: "working", reason: null, cause: null }
            : { ...actor, state: "stopped", reason: text(body.state), cause: text(body.cause) || null },
        ),
      };
      break;
    case "resumed":
      next = { ...next, actors: withActor(next, id, (actor) => ({ ...actor, state: "working", reason: null, cause: null })) };
      break;
    case "actor_exit": {
      const reason = text(body.reason);
      const state: ActorState = exitOf(reason) === "failed" ? "failed" : "ended";
      next = { ...next, actors: withActor(next, id, (actor) => ({ ...actor, state, reason })) };
      break;
    }
    case "full_stop":
      next = { ...next, fullStop: true };
      break;
    case "run_ended":
      next = { ...next, how: text(body.how) };
      break;
  }
  return next;
}

const TAKEN = /^taken in: (.+), for "/;
const NOT_TAKEN = /^not taken in: (.+)$/;

function said(run: Run, words: string, at: number): Run {
  const taken = TAKEN.exec(words);
  if (taken) {
    const read: Read = { tone: "mine", key: "said.taken_in", params: { name: taken[1]! }, actor: null, file: null };
    return { ...entry(run, read, null, words, at), takenIn: [...run.takenIn, taken[1]!] };
  }
  const not = NOT_TAKEN.exec(words);
  if (not) {
    const read: Read = { tone: "warn", key: "said.not_taken", params: { what: not[1]! }, actor: null, file: null };
    return { ...entry(run, read, null, words, at), notTaken: [...run.notTaken, not[1]!] };
  }
  // A run that would not begin says why in a word of its own: that is what the person needs first.
  if (words.startsWith("refused:")) {
    const why = words.slice("refused:".length).trim();
    const read: Read = { tone: "bad", key: "said.refused", params: { words: why }, actor: null, file: null };
    return { ...entry(run, read, null, words, at), refused: why };
  }
  // Before its first record a run says what it is; after, what it says is part of how it went.
  if (run.timeline.length === 0 && !words.startsWith("ended:")) return { ...run, about: [...run.about, words] };
  const read: Read = { tone: "quiet", key: "said.words", params: { words }, actor: null, file: null };
  return entry(run, read, null, words, at);
}

function line(run: Run, told: Line, at: number): Run {
  switch (told.is) {
    case "event":
      return event(run, told.kind, told.body, at);
    case "said":
      return told.text === "" ? run : said(run, told.text, at);
    case "complaint": {
      if (told.text === "") return run;
      const read: Read = { tone: "bad", key: "said.complaint", params: { words: told.text }, actor: null, file: null };
      return entry(run, read, null, told.text, at);
    }
  }
}

/** The run after one more thing it told. */
export function after(run: Run, told: Told, at: number): Run {
  if (told.is === "ended") {
    // Actors whose ending the run did not get to say were ended with it.
    const actors = run.actors.map((actor) =>
      actor.state === "working" || actor.state === "stopped" ? { ...actor, state: "ended" as ActorState } : actor,
    );
    let ended: Run = { ...run, status: "ended", code: told.ended.code, actors };
    // A run that ended badly before any record: what it said of itself is all there is to go by.
    if (!endedWell(told.ended.code) && run.timeline.length === 0) {
      for (const words of run.about) {
        ended = entry(ended, { tone: "warn", key: "said.words", params: { words }, actor: null, file: null }, null, words, at);
      }
    }
    return ended;
  }
  const next = line(run, told.line, at);
  return next.status === "starting" ? { ...next, status: "running" } : next;
}

/** A run that was asked to end, or stopped in full, and has not ended yet. */
export function asked(run: Run): Run {
  return run.status === "running" || run.status === "starting" ? { ...run, status: "ending" } : run;
}

/** Whether what the run's program ended with is a good ending: all done, or ended when asked to. */
export function endedWell(code: number | null): boolean {
  return code === 0 || code === 6;
}
