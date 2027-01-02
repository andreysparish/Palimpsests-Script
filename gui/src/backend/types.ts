/**
 * What the page and the window's shell say to each other. The shapes are
 * the core's (`gui/core`), as it writes them out.
 */

export interface Tools {
  pscript: string | null;
  pscript_run: string | null;
  version: string | null;
}

export interface Models {
  language: boolean;
  vision: boolean;
  speech: boolean;
}

export interface Profile {
  name: string;
  about: string;
  then: string;
  actors: string[];
  takes_files: boolean;
  models: Models;
  /** Which kind of model each actor is given, by its name: `language`, `vision` or `speech`. */
  kinds?: Record<string, string>;
  /** Whether a text file is among the files it takes. */
  takes_text?: boolean;
  /** The actor that can be given again what was said before, in a run made to remember; none if the profile has no such actor. */
  remembers?: string | null;
  /** Whether a run of it can be made to ask a person before a file is written out. */
  asks_out?: boolean;
}

/** What a model is for, as its file says. */
export type ModelKind = "language" | "projector" | "speech" | "embedder";

/** A model of the catalog: a file the person added, and what was read from it. */
export interface Model {
  path: string;
  name: string;
  kind: ModelKind;
  bytes: number;
  architecture: string | null;
  context: number | null;
  /** What the file is by its SHA-256, once it was read whole; nothing until then, or if the file was written since. */
  reckoned?: { sha256: string } | null;
}

/** The catalog after files were added, and why any of them was not. */
/** What a fetch policy on this computer allows, as the program that fetches reads it. */
export interface FetchPolicy {
  allow: boolean;
  hosts: string[];
  through: string[];
  at_most_bytes: number;
  pinned: boolean;
}

export interface FetchState {
  /** Where the fetch policy is looked for. The window never writes it. */
  file: string;
  /** Null if there is no such file. */
  policy: FetchPolicy | null;
  /** Where what is fetched is kept. */
  to: string;
  going: boolean;
}

export type FetchTold =
  | { is: "coming"; bytes: number; of: number | null }
  | { is: "fetched"; file: string; name: string; bytes: number; sha256: string; pinned: boolean }
  | { is: "refused"; why: string }
  | { is: "ended"; well: boolean; stopped: boolean; why: string | null };

/** What a fetch tells, with the catalog as it is once the file was added to it, or why it was not. */
export interface FetchCarried {
  told: FetchTold;
  models: Model[] | null;
  not_added: string | null;
}

export interface Added {
  models: Model[];
  refused: string[];
}

export interface Wanted {
  directory: string;
  profile: string;
  model: string | null;
  vision_model: string | null;
  mmproj: string | null;
  speech_model: string | null;
  n_ctx: number | null;
  /** A model of its own for an actor that writes, by the actor's name. */
  models_for: Record<string, string>;
  /** How many files the run takes in, one after another; null for one. */
  files: number | null;
  /** How many exchanges of what was said before the answering actor is given again; null if each file is answered by itself. */
  remember: number | null;
  /** Whether every file an actor would write out waits for the person to let it through or not. */
  ask_out: boolean;
}

export interface Places {
  directory: string;
  description: string;
  journal: string;
  key: string | null;
  watch: string;
  files_in: string | null;
  files_out: string | null;
  actors: string[];
}

export interface Held {
  stopped: boolean;
  running: boolean;
}

export interface Opened {
  places: Places;
  held: Held;
}

export interface Listed {
  name: string;
  size: number;
  written_ms: number;
}

export interface Files {
  into: Listed[];
  out: Listed[];
}

export interface Text {
  text: string;
  cut: boolean;
}

export type Line =
  | { is: "event"; kind: string; body: Record<string, unknown> }
  | { is: "said"; text: string }
  | { is: "complaint"; text: string };

export type Told = { is: "line"; line: Line } | { is: "ended"; ended: { code: number | null } };

/** Why something could not be done: which thing, and what was said of it. */
export interface Failed {
  what: string;
  why: string;
}

export function isFailed(error: unknown): error is Failed {
  return typeof error === "object" && error !== null && "what" in error && "why" in error;
}

/** Which kind of file a person is asked to choose. */

/** Why the window asks before it closes: what would be cut short. */
export interface CloseAsked {
  /** How many runs are going on. */
  runs: number;
  /** Whether a model is being fetched. */
  fetching: boolean;
}

/** Everything the page asks of the shell. */
export interface Backend {
  /** Whether this is the window, or a page shown without one (a stand-in for trying it). */
  readonly real: boolean;
  tools(): Promise<Tools>;
  /** Ask the person where one of the two programs is: null if they chose none. */
  chooseProgram(which: "pscript" | "pscript_run"): Promise<Tools | null>;
  /** Forget where the programs were said to be, and look for them again. */
  resetTools(): Promise<Tools>;
  profiles(): Promise<Profile[]>;
  /** A place for a new run of this profile that is not there yet. */
  suggestPlace(profile: string): Promise<string>;
  /** Ask the person for a directory, or a file of a kind: null if they chose none. */
  chooseDirectory(): Promise<string | null>;
  /** The catalog of models, as it stands now. */
  listModels(): Promise<Model[]>;
  /** The catalog whenever it changes without the page asking: when a file has been read whole and its SHA-256 is known. Returns how to stop being told. */
  onModels(tell: (models: Model[]) => void): () => void;
  /** Ask the person for model files and add each that is a model. */
  addModels(): Promise<Added>;
  /** What may be fetched from the network, by the fetch policy on this computer. */
  fetchState(): Promise<FetchState>;
  /** Begin fetching a model's file: the person is asked by the window itself whether to. What the fetch tells comes to whoever listens with `onFetch`, its ending last. */
  fetchModel(url: string, sha256: string): Promise<void>;
  /** What any fetch tells, for as long as the page is there. Returns how to stop being told. */
  onFetch(tell: (carried: FetchCarried) => void): () => void;
  /** Stop the fetch that is going on: nothing half-written is kept. */
  stopFetch(): Promise<void>;
  /** Take a model out of the catalog; its file is not touched. */
  forgetModel(path: string): Promise<Model[]>;
  make(wanted: Wanted): Promise<string>;
  open(directory: string): Promise<Opened>;
  /** Begin the run; what it tells comes to `tell` until it has ended. */
  begin(directory: string, tell: (told: Told) => void): Promise<void>;
  askToEnd(directory: string): Promise<void>;
  fullStop(directory: string): Promise<void>;
  /** What the policy of a run made this way would let, before one is made: nothing is made by asking. */
  rulesOfProfile(wanted: Pick<Wanted, "profile" | "files" | "remember" | "ask_out">): Promise<Rules>;
  /** What the policy the run carries lets, rule by rule. */
  rules(directory: string): Promise<Rules>;
  /** What the run holds for a person to let through or not. */
  held(directory: string): Promise<HeldListed>;
  /** Answer one held thing, by the name it is listed under. The run takes the answer within a moment. */
  answerHeld(directory: string, name: string, how: "approve" | "reject"): Promise<void>;
  /** Ask the run to let go on what is paused. False if a request was there already, not heeded yet. */
  setGoing(directory: string): Promise<boolean>;
  files(directory: string): Promise<Files>;
  /** Ask the person for files and put them into the run. The names they have there. */
  addFiles(directory: string): Promise<string[]>;
  /** Put what the person wrote into the run, as a text file. The name it has there. */
  putNote(directory: string, text: string): Promise<string>;
  /** Put what was last dropped on the window into the run: the shell knows which files. */
  putDropped(directory: string): Promise<string[]>;
  readOut(directory: string, name: string): Promise<Text>;
  /** Show a place of the run in the system's file manager. */
  reveal(directory: string, which: "run" | "in" | "out"): Promise<void>;
  verify(directory: string): Promise<string>;
  /** Files held over the window, and dropped on it. Returns how to stop being told. */
  onDrop(dropped: () => void, over: (is: boolean) => void): () => void;
  /** The window was asked to close while runs go on or a model is being fetched. Returns how to stop being told. */
  onCloseAsked(asked: (why: CloseAsked) => void): () => void;
  /** Close the window though runs go on or a model is being fetched: the runs are asked to end first, the fetch is stopped. */
  closeAnyway(): Promise<void>;
  /** The person said to keep the window open: asked to close again, the window asks again. */
  keepOpen(): Promise<void>;
}

/** One thing a run holds for a person. What it says was said by an actor. */
export interface HeldThing {
  /** What it is answered by: the name its file has, number and digest. */
  name: string;
  kind: "message" | "file";
  from: string | null;
  to?: string | null;
  schema?: string | null;
  labels: string[];
  /** The marks one who vouches for it may take off; vouching is not done from the window. */
  may_vouch: string[];
  /** What a message says, or a file of text that waits to be written out, cut where it is long (`more` then). */
  shown?: string | null;
  more?: boolean;
  /** For a file: the name it would be written out under, what it is said to be, its length. */
  file_out?: string | null;
  type?: string | null;
  size?: number | null;
  /** For a file: where its bytes can be read. */
  thing?: string | null;
  /** It carries marks that are not among those listed. */
  marks_cut?: boolean;
}

/** What is held, the earliest first, and how many more there are than are listed. */
export interface HeldListed {
  held: HeldThing[];
  more: number;
  /** Whether the run shows what it holds anywhere: where it does not, nothing can be answered. */
  place: boolean;
}

/** What a run's policy lets, rule by rule, in the order the rules were written. Shown, and nothing is decided by it. */
export interface Rules {
  /** What the kernel names the policy by when the run begins. */
  digest: string;
  /** Rules there are that are not among these. */
  more: number;
  /** Names there are, in these rules, that are not among those given: while either is more than none, what is not shown is not thereby not let. */
  names_more: number;
  messages: { from: string[]; to: string[]; schema: string; hold: boolean; not_with: string[]; vouch: string[] }[];
  boards: { area: string; mode: string; writers: string[]; readers: string[] }[];
  files_in: { to: string; schema: string; types: string[]; max_bytes: number; by: string | null; makes: string | null; max_made_bytes: number | null; labels: string[] }[];
  files_out: { actors: string[]; types: string[]; max_bytes: number; hold: boolean; not_with: string[]; vouch: string[] }[];
  tools: { actors: string[]; tool: string; returns_untrusted: boolean }[];
  searches: { actors: string[]; collection: string; max_passages: number; returns_untrusted: boolean; labels: string[] }[];
  /** Who may ask what of a source of records outside the run; `query` and `sql` are null where the model writes what it asks. */
  queries: { actors: string[]; source: string; query: string | null; sql: string | null; params: string[]; max_rows: number; returns_untrusted: boolean; labels: string[]; not_with: string[] }[];
  things: { actors: string[]; types: string[]; max_bytes: number }[];
  signals: { from: string[]; signal: string }[];
  stop_requests: { from: string[]; targets: string[]; levels: string[] }[];
  stops: { target: string; level: string; budget: string | null; over: number; window_ms: number; signal: string | null }[];
}
