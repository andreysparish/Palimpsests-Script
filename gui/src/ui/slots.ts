import type { Model, ModelKind, Profile, Wanted } from "../backend/types";

/**
 * A place in a run that a model of the catalog can be put into: one for
 * each actor that writes, two for an actor that looks (its model and the
 * file that makes a picture into what the model reads), one for an actor
 * that listens.
 */
export interface Slot {
  key: string;
  /** Which sentence names it, and the actor it is for, if it is one actor's. */
  label: "writes" | "writes_all" | "looks" | "projector" | "listens";
  actor: string | null;
  /** Which kind of model of the catalog fits it. */
  takes: ModelKind;
}

/** The places of a profile, in the order its actors are told. */
export function slotsOf(profile: Profile): Slot[] {
  const kinds = profile.kinds ?? {};
  // A `pscript` that does not say which actor is given what: one model for all that write.
  if (profile.actors.some((actor) => !kinds[actor])) {
    const slots: Slot[] = [];
    if (profile.models.vision) slots.push({ key: "vision", label: "looks", actor: null, takes: "language" }, { key: "mmproj", label: "projector", actor: null, takes: "projector" });
    if (profile.models.speech) slots.push({ key: "speech", label: "listens", actor: null, takes: "speech" });
    if (profile.models.language) slots.push({ key: "*", label: "writes_all", actor: null, takes: "language" });
    return slots;
  }
  return profile.actors.flatMap((actor): Slot[] => {
    switch (kinds[actor]) {
      case "vision":
        return [
          { key: "vision", label: "looks", actor, takes: "language" },
          { key: "mmproj", label: "projector", actor, takes: "projector" },
        ];
      case "speech":
        return [{ key: "speech", label: "listens", actor, takes: "speech" }];
      default:
        // Under a name no other place has, whatever the actor is called.
        return [{ key: `actor:${actor}`, label: "writes", actor, takes: "language" }];
    }
  });
}

/** Which model is in which place: a model's file, or nothing for the toy model. */
export type Picks = Record<string, string | null>;

/**
 * The picks after a model was put into a place. The first model that writes is put into
 * every place for one that writes that has not been chosen for yet: most runs are one model
 * throughout, and it is said once.
 */
export function picked(profile: Profile, picks: Picks, key: string, file: string | null): Picks {
  const next: Picks = { ...picks, [key]: file };
  const slots = slotsOf(profile);
  if (file === null || slots.find((slot) => slot.key === key)?.label !== "writes") return next;
  for (const slot of slots) {
    if (slot.label === "writes" && picks[slot.key] === undefined) next[slot.key] = file;
  }
  return next;
}

/** How many files a run made here takes before it ends by itself. */
export const FILES = 200;
/** How many exchanges of what was said before a run made to remember gives its answering actor again. */
export const REMEMBERS = 6;

/** How many tokens a run's models are asked to hold at once, unless told otherwise. */
const HOLDS = 4096;

/** The models of the catalog that fit a place. */
export function fitting(slot: Slot, models: Model[]): Model[] {
  return models.filter((model) => model.kind === slot.takes);
}

/** What a run of a profile is asked to be besides its models and its place: what its policy hangs on. */
export function askedOf(profile: Profile, remember = false, askOut = false): Pick<Wanted, "profile" | "files" | "remember" | "ask_out"> {
  return {
    profile: profile.name,
    files: profile.takes_files ? FILES : null,
    // Only a profile with an actor that can be given it again, in a run that takes more than one file.
    remember: remember && profile.takes_files && profile.remembers ? REMEMBERS : null,
    // Only a profile that writes files out, in a run that stays open for the person's answer.
    ask_out: askOut && profile.takes_files && profile.asks_out === true,
  };
}

/** What is asked of `pscript init`, or which sentence says why it cannot be yet. */
export function wantedOf(
  profile: Profile | null,
  directory: string,
  picks: Picks,
  models: Model[],
  remember = false,
  askOut = false,
): Wanted | { problem: string } {
  if (!profile) return { problem: "new.problem.profile" };
  if (directory.trim() === "") return { problem: "new.problem.place" };
  const slots = slotsOf(profile);
  // Only what is still in the catalog, and fits the place it is in.
  const of = (key: string): string | null => {
    const slot = slots.find((one) => one.key === key);
    const file = slot ? (picks[key] ?? null) : null;
    return slot && file !== null && fitting(slot, models).some((model) => model.path === file) ? file : null;
  };
  if ((of("vision") === null) !== (of("mmproj") === null)) return { problem: "new.problem.vision_pair" };
  const own: Record<string, string> = {};
  for (const slot of slots) {
    const file = slot.label === "writes" ? of(slot.key) : null;
    if (slot.actor !== null && file !== null) own[slot.actor] = file;
  }
  return {
    directory: directory.trim(),
    model: of("*"),
    vision_model: of("vision"),
    mmproj: of("mmproj"),
    speech_model: of("speech"),
    // No model that writes is asked to hold more at once than it says it can.
    n_ctx: holds(
      [of("*"), of("vision"), ...Object.values(own)].flatMap((file) => models.find((model) => model.path === file)?.context ?? []),
    ),
    models_for: own,
    // A run that takes files takes them one after another, as a conversation goes, until it is ended.
    ...askedOf(profile, remember, askOut),
  };
}

/** What the models chosen are asked to hold at once: nothing said, unless one of them holds less than is asked by default. */
function holds(contexts: number[]): number | null {
  const least = Math.min(HOLDS, ...contexts);
  return least < HOLDS ? Math.max(256, least) : null;
}
