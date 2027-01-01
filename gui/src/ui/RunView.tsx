import { useCallback, useEffect, useRef, useState } from "react";

import type { Backend, Files, Opened, Text } from "../backend/types";
import { Held } from "./Held";
import { Rules } from "./Rules";
import { t, tn, tr, useLocale, verbatim } from "../i18n";
import { endedWell, type Actor, type Entry, type Run } from "../run/state";
import { Dialog } from "./Dialog";
import { bytes, clock } from "./format";
import { Icon } from "./Icon";
import { Problem, Said, whyOf, type Why } from "./Problem";
import { lastPart } from "./recent";

interface Props {
  backend: Backend;
  directory: string;
  run: Run;
  /** Whether the run takes words written here, as a text file. */
  takesText: boolean;
  /** What the person wrote to this run, by the name each was given; kept while the window is open. */
  notes: Record<string, string>;
  onNote: (name: string, words: string) => void;
  /** Why the run could not be begun, if it could not. */
  notBegun: Why | null;
  /** Begin the run, ask it to end, or stop it in full. Each says why if it could not. */
  onBegin: () => Promise<void>;
  onAskToEnd: () => Promise<void>;
  onFullStop: () => Promise<void>;
  /** Ask the run to let go on what is paused. False if a request was there already, not heeded yet. */
  onSetGoing: () => Promise<boolean>;
  onForget: () => void;
}

/** The standings a rule puts an actor in that an operator may end: the run's own words for them. */
const PAUSES = ["paused", "holding", "switched"];

const TONE_ICON: Record<Entry["tone"], string> = { plain: "dot", good: "check", warn: "warn", bad: "cross", quiet: "dot", mine: "in" };
// What each mark says, for a reader of the screen: the picture is not read out.
const TONE_WORD: Partial<Record<Entry["tone"], string>> = { warn: "run.tone.warn", bad: "run.tone.bad" };
// What is always told of a run read as a conversation, whatever its tone: how it stopped and how it ended.
const ENDINGS = new Set(["run_ended", "full_stop", "stop_effect"]);
/** What came of a thing that was held: shown where the holding was, so that it is not left standing as a warning. */
const ANSWERS = new Set([
  "message_released",
  "message_rejected",
  "message_replaced",
  "message_vouched",
  "file_out_released",
  "file_out_rejected",
  "file_out_vouched",
]);

/** How the run stands, in a word and a picture: never by colour alone. */
function StatusPill({ run }: { run: Run }) {
  const well = run.status === "ended" && endedWell(run.code);
  const tone = run.status === "ended" ? (well ? "good" : "bad") : run.status === "ready" ? "quiet" : run.status === "ending" ? "warn" : "live";
  const icon = run.status === "ended" ? (well ? "check" : "cross") : run.status === "ready" ? "dot" : run.status === "ending" ? "pause" : "play";
  const going = run.status === "starting" || run.status === "running" || run.status === "ending";
  return (
    <span className="status">
      {/* A change of standing is said to whoever listens; the seconds going by are not. */}
      <span role="status">
        <span className={`pill ${tone}`}>
          <Icon name={icon} />
          {t(`run.status.${run.status}`)}
        </span>
      </span>
      {going && run.began !== null ? <Elapsed since={run.began} /> : null}
    </span>
  );
}

/** How long the run has gone on: a sign that it does, while a model is at work and says nothing. */
function Elapsed({ since }: { since: number }) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const tick = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(tick);
  }, []);
  const seconds = Math.max(0, Math.floor((now - since) / 1000));
  const shown = `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
  return (
    <span className="elapsed" aria-hidden="true">
      {shown}
    </span>
  );
}

/** A sentence of the timeline. What the run said in its own words is marked as English within it. */
function Sentence({ entry }: { entry: Entry }) {
  const own = entry.key.startsWith("said.") ? (["words", "what"] as const).find((name) => typeof entry.params[name] === "string") : undefined;
  if (own === undefined) return <>{t(entry.key, entry.params)}</>;
  return <>{tr(entry.key, { [own]: <Said words={String(entry.params[own])} /> })}</>;
}

function ActorRow({ actor }: { actor: Actor }) {
  const icon = actor.state === "working" ? "play" : actor.state === "stopped" ? "pause" : actor.state === "failed" ? "cross" : "check";
  return (
    <li className={`actor ${actor.state}`}>
      <Icon name={icon} />
      <span className="actor-name">{verbatim(actor.id)}</span>
      <span className="actor-state">
        {t(`run.actor.${actor.state}`)}
        {(actor.state === "failed" || actor.state === "stopped") && actor.reason ? <> — <Said words={actor.reason} /></> : null}
      </span>
      <span className="actor-class" lang="en">
        {verbatim(actor.cls)}
      </span>
    </li>
  );
}

/** How many letters of what a model wrote are shown in the page before the rest is asked for. */
const SHOWN_AT_MOST = 900;

/**
 * What a model wrote, in its place among what happened: read from the run's folder when it
 * is first shown, and shown as text, whatever is in it.
 */
function Answer({
  backend,
  directory,
  name,
  actor,
  onAll,
  onRead,
}: {
  backend: Backend;
  directory: string;
  name: string;
  actor: string | null;
  onAll: () => void;
  /** Its text has come, and it is taller than it was. */
  onRead: () => void;
}) {
  const [text, setText] = useState<Text | null>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let current = true;
    backend
      .readOut(directory, name)
      .then((read) => {
        if (current) setText(read);
      })
      .then(() => {
        if (current) onRead();
      })
      .catch(() => {
        if (current) setFailed(true);
      });
    return () => {
      current = false;
    };
    // Asked for once for a file: what is done when it has come may change, the file does not.
  }, [backend, directory, name]);
  const long = text !== null && (text.cut || text.text.length > SHOWN_AT_MOST);
  return (
    <div className="answer">
      <div className="answer-head">
        <span className="sr-only">{t("run.theirs")}</span>
        {actor ? (
          <span className="chip quiet" lang="en">
            {verbatim(actor)}
          </span>
        ) : null}
        <span className="answer-name">
          <Icon name="file" /> {verbatim(name)}
        </span>
      </div>
      {text !== null ? (
        // What a model wrote is in whatever language it wrote: the page does not say which.
        <p className="answer-text" lang="">
          {verbatim(long ? `${text.text.slice(0, SHOWN_AT_MOST)}…` : text.text)}
        </p>
      ) : (
        <p className="hint">{failed ? t("run.answer.unread") : t("run.answer.reading")}</p>
      )}
      {long || failed ? (
        <button type="button" className="link" onClick={onAll}>
          {t("run.answer.all")}
          <span className="sr-only"> {verbatim(name)}</span>
        </button>
      ) : null}
    </div>
  );
}

export function RunView({ backend, directory, run, takesText, notes, onNote, notBegun, onBegin, onAskToEnd, onFullStop, onSetGoing, onForget }: Props) {
  useLocale();
  const [opened, setOpened] = useState<Opened | null>(null);
  const [files, setFiles] = useState<Files>({ into: [], out: [] });
  const [problem, setProblem] = useState<Why | null>(null);
  const [every, setEvery] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [shown, setShown] = useState<{ name: string; text: Text | null; failed: string | null } | null>(null);
  const [checked, setChecked] = useState<{ said: string; held: boolean } | null>(null);
  const [busy, setBusy] = useState(false);
  const [over, setOver] = useState(false);
  // What the person is writing to the run, and what they wrote before, by the name it was given.
  const [note, setNote] = useState("");
  const [sending, setSending] = useState(false);
  // What was paused was asked to go on, and the run has not said yet that it does.
  const [askedOn, setAskedOn] = useState(false);
  const [askedBefore, setAskedBefore] = useState(false);
  // The button was where the keyboard was when it was pressed: when its notice goes, the title is.
  const fromButton = useRef(false);
  const write = useRef<HTMLTextAreaElement>(null);
  // The moment, told again each second while the run goes: for saying whether anything is still being done.
  const [now, setNow] = useState(() => Date.now());
  const log = useRef<HTMLDivElement>(null);
  const atEnd = useRef(true);

  const going = run.status === "starting" || run.status === "running" || run.status === "ending";

  const fail = (error: unknown) => setProblem(whyOf(error));
  // For which standing of the run the folder was last looked at: what is known of a stop file is as old as that.
  const lookedFor = useRef<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      setFiles(await backend.files(directory));
    } catch {
      /* the directories are made when the run begins */
    }
  }, [backend, directory]);

  // Look at the run's folder: where it keeps what, and whether a stop or running file is there.
  const looks = useRef(0);
  const look = useCallback(
    async (standing: string, quietly = false) => {
      // Looks can overlap: only the answer to the newest is kept.
      const mine = ++looks.current;
      try {
        const one = await backend.open(directory);
        if (mine !== looks.current) return;
        lookedFor.current = standing;
        setOpened(one);
      } catch (error) {
        // One that is made over and over says what failed once, by the look that was asked for.
        if (mine === looks.current && !quietly) setProblem(whyOf(error));
      }
    },
    [backend, directory],
  );

  // Looked at when the page is come to, whenever the run's standing changes, and whenever the
  // window is come back to: a person may have removed a file meanwhile, and that is theirs to do.
  useEffect(() => {
    void look(run.status);
    const again = () => void look(run.status, true);
    window.addEventListener("focus", again);
    return () => window.removeEventListener("focus", again);
  }, [look, run.status]);

  // The files are listed again whenever the run says one came in or was written out, and when it ends.
  useEffect(() => {
    void refresh();
  }, [refresh, run.writtenOut, run.takenIn.length, run.notTaken.length, run.status]);

  // The timeline follows what is newest, unless the person has scrolled back to read.
  const follow = useCallback(() => {
    const list = log.current;
    if (list && atEnd.current) list.scrollTop = list.scrollHeight;
  }, []);
  useEffect(follow, [follow, run.timeline.length, every]);

  const takesFiles = opened?.places.files_in != null;

  const put = useCallback(
    async (dropped: boolean) => {
      setProblem(null);
      try {
        // Which files they are, the shell knows: from its own dialog, or from what the system said was dropped.
        if (dropped) await backend.putDropped(directory);
        else await backend.addFiles(directory);
        await refresh();
      } catch (error) {
        fail(error);
      }
    },
    [backend, directory, refresh],
  );

  useEffect(() => {
    if (!takesFiles) return;
    return backend.onDrop(() => void put(true), setOver);
  }, [backend, put, takesFiles]);

  // What was written is given to the run as a text file, which the shell names.
  const send = async () => {
    const words = note.trim();
    if (words === "" || sending) return;
    setSending(true);
    setProblem(null);
    try {
      const name = await backend.putNote(directory, words);
      onNote(name, words);
      setNote("");
      await refresh();
    } catch (error) {
      fail(error);
    } finally {
      setSending(false);
      // Back where it was written, for the next.
      write.current?.focus();
    }
  };

  useEffect(() => {
    if (run.status !== "running") return;
    const tick = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(tick);
  }, [run.status]);

  const act = async (what: () => Promise<void>) => {
    setBusy(true);
    setProblem(null);
    try {
      await what();
    } catch (error) {
      fail(error);
    } finally {
      setBusy(false);
    }
  };

  const show = async (name: string) => {
    setShown({ name, text: null, failed: null });
    try {
      const text = await backend.readOut(directory, name);
      setShown({ name, text, failed: null });
    } catch (error) {
      setShown({ name, text: null, failed: whyOf(error).why });
    }
  };

  const check = () =>
    act(async () => {
      try {
        setChecked({ said: await backend.verify(directory), held: true });
      } catch (error) {
        setChecked({ said: whyOf(error).why, held: false });
      }
    });

  // A run that takes files is read as a conversation: what was given, what came of it, and
  // what went wrong. Every step between is there to be shown, and is not shown unasked.
  const entries = every
    ? run.timeline
    : run.timeline.filter((entry) =>
        takesFiles
          ? entry.tone === "mine" || entry.file !== null || entry.tone === "warn" || entry.tone === "bad" || ENDINGS.has(entry.kind ?? "") || ANSWERS.has(entry.kind ?? "")
          : entry.tone !== "quiet",
      );
  // The models are at it: something was given that nothing has come of yet, or the run did
  // something a moment ago; and no actor is held, which a person would wait on in vain.
  let last: Entry | undefined;
  for (let at = run.timeline.length - 1; at >= 0 && last === undefined; at -= 1) {
    const entry = run.timeline[at]!;
    if (entry.tone === "mine" || entry.file !== null) last = entry;
  }
  const newest = run.timeline.at(-1);
  const held = run.actors.some((actor) => actor.state === "stopped");
  // The actors a rule set aside and an operator may let go on; one that was stopped is not among them.
  const paused = run.actors.filter((actor) => actor.state === "stopped" && PAUSES.includes(actor.reason ?? ""));
  const pausedNow = paused.map((actor) => actor.id).join(", ");
  const working =
    takesFiles && run.status === "running" && !held && last !== undefined && (last.tone === "mine" || (newest !== undefined && now - newest.at < 4000));
  // What was written or given and is not taken in yet: shown at once, as waiting.
  const waitingIn = files.into.map((file) => file.name).filter((name) => !run.takenIn.includes(name));
  const hidden = run.timeline.length - entries.length;
  // A stop file is in the way: seen in the folder, or made by this run and not looked for since it ended.
  const stopped = !going && (opened?.held.stopped === true || (run.fullStop && lookedFor.current !== "ended"));
  // A run goes on here that this page did not begin, or one ended without being able to say so.
  const leftRunning = !going && opened?.held.running === true;
  const wantsFile =
    run.status === "running" && takesFiles && run.takenIn.length === 0 && run.notTaken.length === 0 && files.into.length === 0;
  const code = run.code === null ? "run.code.none" : run.code >= 0 && run.code <= 6 ? `run.code.${run.code}` : "run.code.other";

  // Asked to go on, the run says so within a moment; if it does not, it may be asked again.
  useEffect(() => {
    if (!askedOn) return;
    if (pausedNow === "") {
      setAskedOn(false);
      setAskedBefore(false);
      if (fromButton.current) document.getElementById("run-title")?.focus();
      fromButton.current = false;
      return;
    }
    const again = setTimeout(() => setAskedOn(false), 5000);
    return () => clearTimeout(again);
  }, [askedOn, pausedNow]);

  // While such a run is there, the folder is looked at again every little while: it may end.
  useEffect(() => {
    if (!leftRunning) return;
    const tick = setInterval(() => void look(run.status, true), 2000);
    return () => clearInterval(tick);
  }, [leftRunning, look, run.status]);

  return (
    <section className="page run" aria-labelledby="run-title">
      <header className="run-head">
        <div className="run-title">
          <h1 id="run-title" tabIndex={-1}>{verbatim(lastPart(directory))}</h1>
          <StatusPill run={run} />
        </div>
        <p className="path run-where">{verbatim(directory)}</p>
        <div className="actions">
          {run.status === "ready" || run.status === "ended" ? (
            <button
              type="button"
              className="primary"
              disabled={busy || opened === null || stopped || leftRunning}
              aria-describedby={stopped ? "run-stopped" : leftRunning ? "run-left" : undefined}
              onClick={() => void act(onBegin)}
            >
              <Icon name="play" />
              {run.status === "ended" ? t("run.begin_again") : t("run.begin")}
            </button>
          ) : null}
          {going || leftRunning ? (
            <button type="button" disabled={busy || run.status === "ending"} onClick={() => void act(onAskToEnd)}>
              <Icon name="end" />
              {t("run.end")}
            </button>
          ) : null}
          {going || leftRunning ? (
            <button type="button" className="danger" disabled={busy} onClick={() => setConfirming(true)}>
              <Icon name="stop" />
              {t("run.full_stop")}
            </button>
          ) : null}
          {run.status === "ended" ? (
            <button type="button" disabled={busy} onClick={() => void check()}>
              <Icon name="shield" />
              {t("run.check")}
            </button>
          ) : null}
          <button type="button" className="ghost" onClick={() => void backend.reveal(directory, "run").catch(fail)}>
            <Icon name="folder" />
            {t("run.reveal")}
          </button>
          {!going && !leftRunning ? (
            <button type="button" className="ghost" onClick={onForget}>
              {t("run.forget")}
            </button>
          ) : null}
        </div>
      </header>

      {/* What changes while the person looks elsewhere is said here, once, to whoever listens. */}
      <div className="notices" aria-live="polite">
        {problem ? <Problem problem={problem} /> : null}
        {notBegun && run.status === "ready" ? <Problem problem={notBegun} /> : null}
        {stopped ? (
          <div className="notice warn" id="run-stopped">
            <Icon name="stop" />
            <div>
              <p>{tr("run.notice.stopped", { file: <Said words={opened ? `${opened.places.watch}/stop` : "stop"} /> })}</p>
              <button type="button" onClick={() => void look(run.status)}>
                {t("run.notice.look_again")}
              </button>
            </div>
          </div>
        ) : null}
        {leftRunning ? (
          <div className="notice warn" id="run-left">
            <Icon name="warn" />
            <div>
              <p>{tr("run.notice.running", { file: <Said words={opened ? `${opened.places.watch}/running` : "running"} /> })}</p>
              <p className="hint">{t("run.notice.running.can")}</p>
            </div>
          </div>
        ) : null}
        {paused.length > 0 && run.status === "running" ? (
          <div className="notice warn" id="run-paused">
            <Icon name="pause" />
            <div>
              <p>
                {tr("run.notice.paused", {
                  actors: paused.map((actor, at) => (
                    <span key={actor.id}>
                      {at > 0 ? ", " : null}
                      {verbatim(actor.id)}
                      {actor.cause ? (
                        <>
                          {" ("}
                          <Said words={actor.cause} />
                          {")"}
                        </>
                      ) : null}
                    </span>
                  )),
                })}
              </p>
              <p className="hint">{t("run.notice.paused.can")}</p>
              {askedBefore ? <p className="hint">{t("run.set_going.there")}</p> : null}
              <button
                type="button"
                aria-disabled={busy || askedOn}
                onClick={(pressed) => {
                  if (busy || askedOn) return;
                  fromButton.current = document.activeElement === pressed.currentTarget;
                  void act(async () => {
                    setAskedBefore(!(await onSetGoing()));
                    setAskedOn(true);
                  });
                }}
              >
                <Icon name="play" />
                {askedOn ? t("run.set_going.asked") : t("run.set_going")}
              </button>
            </div>
          </div>
        ) : null}
        {wantsFile ? (
          <p className="notice">
            <Icon name="in" />
            <span>{t("run.notice.wants_file")}</span>
          </p>
        ) : null}
        {run.waiting > 0 && run.status !== "ended" ? (
          <div className="notice warn" id="run-waiting">
            <Icon name="pause" />
            <div>
              <p>{tn("run.notice.waiting", run.waiting)}</p>
              <Held backend={backend} directory={directory} going={run.status === "running"} />
            </div>
          </div>
        ) : null}
        {run.status === "ended" ? (
          <p className={endedWell(run.code) ? "notice good" : "notice bad"}>
            <Icon name={endedWell(run.code) ? "check" : "cross"} />
            <span>
              {run.refused ? (
                <>
                  {t("run.refused")} <Said words={run.refused} />
                </>
              ) : (
                t(code, { code: run.code ?? 0 })
              )}
            </span>
          </p>
        ) : null}
        {checked ? (
          <p className={checked.held ? "notice good" : "notice bad"}>
            <Icon name={checked.held ? "shield" : "cross"} />
            <span>
              {checked.held ? t("run.checked.held") : t("run.checked.failed")} <Said words={checked.said} />
            </span>
          </p>
        ) : null}
      </div>

      <div className="run-body">
        <div className="run-main">
          <div className="section-head">
            <h2 id="log-title">{t("run.timeline")}</h2>
            <label className="toggle">
              <input type="checkbox" checked={every} onChange={(event) => setEvery(event.target.checked)} />
              {t("run.timeline.every")}
              {!every && hidden > 0 ? <span className="count">{tn("run.timeline.hidden", hidden)}</span> : null}
            </label>
          </div>
          {/* The place of the record is there from the first, so that what comes into it is said. */}
          <div
            ref={log}
            className="timeline"
            role="log"
            aria-labelledby="log-title"
            tabIndex={0}
            onScroll={(event) => {
              const list = event.currentTarget;
              atEnd.current = list.scrollHeight - list.scrollTop - list.clientHeight < 24;
            }}
          >
            {entries.length === 0 ? (
              <p className="empty">{run.status === "ready" ? t("run.timeline.ready") : t("run.timeline.nothing")}</p>
            ) : (
              <ol>
                {entries.map((entry) =>
                  entry.tone === "mine" ? (
                    // What the person gave: on their side, as they gave it.
                    <li key={entry.id} className="entry mine">
                      <div className="bubble">
                        <span className="sr-only">{t("run.mine")} </span>
                        {notes[String(entry.params.name)] !== undefined ? (
                          <span className="bubble-text">{verbatim(notes[String(entry.params.name)]!)}</span>
                        ) : (
                          <span className="bubble-file">
                            <Icon name="file" /> {verbatim(String(entry.params.name))}
                          </span>
                        )}
                        <time className="entry-time" dateTime={new Date(entry.at).toISOString()}>
                          {clock(entry.at)}
                        </time>
                      </div>
                    </li>
                  ) : takesFiles && entry.file !== null ? (
                    <li key={entry.id} className="entry theirs">
                      <Answer backend={backend} directory={directory} name={entry.file} actor={entry.actor} onAll={() => void show(entry.file!)} onRead={follow} />
                    </li>
                  ) : (
                  <li key={entry.id} className={`entry ${entry.tone}`}>
                    <time className="entry-time" dateTime={new Date(entry.at).toISOString()}>
                      {clock(entry.at)}
                    </time>
                    {entry.tone === "plain" || entry.tone === "quiet" ? <span aria-hidden="true" /> : <Icon name={TONE_ICON[entry.tone]} />}
                    <div className="entry-text">
                      <span>
                        {TONE_WORD[entry.tone] ? <span className="sr-only">{t(TONE_WORD[entry.tone]!)} </span> : null}
                        <Sentence entry={entry} />
                      </span>
                      {entry.file ? (
                        <button type="button" className="link" onClick={() => void show(entry.file!)}>
                          {t("run.file.read")}
                          <span className="sr-only"> {verbatim(entry.file)}</span>
                        </button>
                      ) : null}
                      {every && entry.kind ? (
                        <details>
                          <summary>{t("run.entry.record")}</summary>
                          <pre className="said" lang="en">
                            {verbatim(entry.raw)}
                          </pre>
                        </details>
                      ) : null}
                    </div>
                  </li>
                  ),
                )}
              </ol>
            )}
            {takesFiles && waitingIn.length > 0 ? (
              <ul className="pending" aria-label={t("run.pending")}>
                {waitingIn.map((name) => (
                  <li key={name} className="entry mine">
                    <div className="bubble waits">
                      {notes[name] !== undefined ? (
                        <span className="bubble-text">{verbatim(notes[name]!)}</span>
                      ) : (
                        <span className="bubble-file">
                          <Icon name="file" /> {verbatim(name)}
                        </span>
                      )}
                      <span className="entry-time">{going ? t("run.pending.going") : t("run.pending.before")}</span>
                    </div>
                  </li>
                ))}
              </ul>
            ) : null}
            {working ? (
              <p className="at-work">
                <span className="dots" aria-hidden="true">
                  <span />
                  <span />
                  <span />
                </span>
                {t("run.working")}
              </p>
            ) : null}
          </div>

          {takesFiles ? (
            <div
              className={over ? "composer over" : "composer"}
              // In the window the shell says what is held over it and dropped on it; a page alone is
              // kept from opening a file dropped on it in place of itself.
              onDragOver={(event) => event.preventDefault()}
              onDrop={(event) => event.preventDefault()}
            >
              {takesText ? (
                <label className="composer-write">
                  <span className="sr-only">{t("run.note.label")}</span>
                  <textarea
                    ref={write}
                    rows={2}
                    value={note}
                    // As many letters as a run reads of a text it is given, in any script.
                    maxLength={4000}
                    placeholder={t("run.note.placeholder")}
                    onChange={(event) => setNote(event.target.value)}
                    onKeyDown={(event) => {
                      // Enter gives it; with Shift it is a new line, as in other places where one writes to be answered.
                      // Not while a letter is being put together from several keys, however the webview says so.
                      if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing && event.keyCode !== 229) {
                        event.preventDefault();
                        void send();
                      }
                    }}
                  />
                </label>
              ) : (
                <div className="composer-text">
                  <strong>{t("run.files.add.title")}</strong>
                </div>
              )}
              <div className="composer-actions">
                <span className="hint">{going ? t("run.files.add.going") : t("run.files.add.before")}</span>
                <button type="button" onClick={() => void put(false)}>
                  <Icon name="in" />
                  {t("run.files.add")}
                </button>
                {takesText ? (
                  <button type="button" className="primary" disabled={sending || note.trim() === ""} onClick={() => void send()}>
                    {t("run.note.send")}
                  </button>
                ) : null}
              </div>
            </div>
          ) : null}
        </div>

        <aside className="run-side" aria-label={t("run.side")}>
          <section aria-labelledby="actors-title">
            <h2 id="actors-title">{t("run.actors")}</h2>
            {run.actors.length === 0 ? (
              <ul className="actors">
                {(opened?.places.actors ?? []).map((id) => (
                  <li key={id} className="actor waiting">
                    <Icon name="dot" />
                    <span className="actor-name">{verbatim(id)}</span>
                    <span className="actor-state">{t("run.actor.not_started")}</span>
                  </li>
                ))}
              </ul>
            ) : (
              <ul className="actors">
                {run.actors.map((actor) => (
                  <ActorRow key={actor.id} actor={actor} />
                ))}
              </ul>
            )}
            <dl className="counts">
              <div>
                <dt>{t("run.count.messages")}</dt>
                <dd>{run.messages}</dd>
              </div>
              <div>
                <dt>{t("run.count.denied")}</dt>
                <dd>{run.denied}</dd>
              </div>
              <div>
                <dt>{t("run.count.waiting")}</dt>
                <dd>{run.waiting}</dd>
              </div>
            </dl>
          </section>

          {takesFiles ? (
            <section aria-labelledby="out-title">
              <div className="section-head">
                <h2 id="out-title">{t("run.files.out")}</h2>
                <button type="button" className="link" onClick={() => void backend.reveal(directory, "out").catch(fail)}>
                  {t("run.files.open_folder")}
                  <span className="sr-only"> — {t("run.files.out")}</span>
                </button>
              </div>
              {files.out.length === 0 ? (
                <p className="empty">{t("run.files.out.none")}</p>
              ) : (
                <ul className="files">
                  {files.out.map((file) => (
                    <li key={file.name}>
                      <button type="button" className="file" onClick={() => void show(file.name)}>
                        <Icon name="file" />
                        <span className="file-name">{verbatim(file.name)}</span>
                        <span className="file-size">{bytes(file.size)}</span>
                      </button>
                    </li>
                  ))}
                </ul>
              )}
            </section>
          ) : null}

          {takesFiles ? (
            <section aria-labelledby="in-title">
              <h2 id="in-title">{t("run.files.in")}</h2>
              {files.into.length === 0 && run.takenIn.length === 0 ? (
                <p className="empty">{t("run.files.in.none")}</p>
              ) : (
                <ul className="files">
                  {files.into.map((file) => (
                    <li key={file.name} className="file still">
                      <Icon name="file" />
                      <span className="file-name">{verbatim(file.name)}</span>
                      <span className="file-size">{t("run.files.in.waiting")}</span>
                    </li>
                  ))}
                  {run.takenIn.map((name, at) => (
                    <li key={`${name}-${at}`} className="file still">
                      <Icon name="check" />
                      <span className="file-name">{verbatim(name)}</span>
                      <span className="file-size">{t("run.files.in.taken")}</span>
                    </li>
                  ))}
                </ul>
              )}
            </section>
          ) : null}

          <details className="about-run">
            <summary>{t("run.about")}</summary>
            <dl className="places">
              <dt>{t("run.about.journal")}</dt>
              <dd className="path">{verbatim(opened?.places.journal ?? "—")}</dd>
              <dt>{t("run.about.key")}</dt>
              <dd className="path">{verbatim(opened?.places.key ?? t("run.about.key.none"))}</dd>
            </dl>
            {run.about.length > 0 ? (
              <ul className="plain said" lang="en">
                {run.about.map((words, at) => (
                  <li key={at}>{verbatim(words)}</li>
                ))}
              </ul>
            ) : (
              <p className="hint">{t("run.about.later")}</p>
            )}
          </details>
          <Rules backend={backend} directory={directory} />
        </aside>
      </div>

      {confirming ? (
        <Dialog
          title={t("stop.title")}
          onClose={() => setConfirming(false)}
          actions={
            <>
              <button type="button" autoFocus onClick={() => setConfirming(false)}>
                {t("stop.cancel")}
              </button>
              <button
                type="button"
                className="danger"
                onClick={() => {
                  setConfirming(false);
                  void act(onFullStop);
                }}
              >
                <Icon name="stop" />
                {t("stop.confirm")}
              </button>
            </>
          }
        >
          <p>{t("stop.what")}</p>
          <ul className="plain">
            <li>{t("stop.effect.1")}</li>
            <li>{t("stop.effect.2")}</li>
            <li>{t("stop.effect.3")}</li>
          </ul>
          <p className="hint">{t("stop.instead")}</p>
        </Dialog>
      ) : null}

      {shown ? (
        <Dialog
          wide
          title={verbatim(shown.name)}
          onClose={() => setShown(null)}
          actions={
            <button type="button" autoFocus onClick={() => setShown(null)}>
              {t("shown.close")}
            </button>
          }
        >
          <p className="hint">{t("shown.note")}</p>
          {shown.failed ? (
            <Problem problem={{ what: "files", why: shown.failed }} />
          ) : shown.text === null ? (
            <p className="empty">{t("shown.reading")}</p>
          ) : (
            <>
              {/* What a model wrote is in whatever language it wrote: the page does not say which. */}
              <pre className="shown-text" tabIndex={0} lang="">
                {verbatim(shown.text.text)}
              </pre>
              {shown.text.cut ? <p className="hint">{t("shown.cut")}</p> : null}
            </>
          )}
        </Dialog>
      ) : null}
    </section>
  );
}
