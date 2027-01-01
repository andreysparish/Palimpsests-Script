import { useCallback, useEffect, useRef, useState } from "react";
import type { Backend, HeldListed, HeldThing } from "../backend/types";
import { t, tr, useLocale, verbatim } from "../i18n";
import { bytes } from "./format";
import { Icon } from "./Icon";
import { Problem, Said, type Why, whyOf } from "./Problem";

/** How often what is held is looked for again while something waits, in milliseconds. */
const LOOK_EVERY = 3000;
/** The name the window answers under, which the journal records with each answer. */
const AS = "window";
const COMMAND = "pscript held";

interface Props {
  backend: Backend;
  directory: string;
  /** Whether the run goes on: only then is anything listed or answered. */
  going: boolean;
}

/** Whether a thing is shown here whole: only then is it let through from here. */
export function shownWhole(thing: HeldThing): boolean {
  return thing.more !== true && typeof thing.shown === "string";
}

/**
 * What a run holds for a person, and the two answers that need nothing
 * but a decision: it goes on as it is, or it does not. What is shown was
 * said by a model or taken from what it was given; it is shown as text,
 * and nothing is done by it. What is not shown whole (a file that is no
 * text or is long, a message that is cut) is not let through from here:
 * the shell refuses it too.
 */
export function Held({ backend, directory, going }: Props) {
  useLocale();
  const [listed, setListed] = useState<HeldListed | null>(null);
  // Two looks one after another that found nothing: the moment between a thing being held and
  // its file being there is not taken for nothing being shown.
  const [empty, setEmpty] = useState(0);
  const [listProblem, setListProblem] = useState<Why | null>(null);
  const [answerProblem, setAnswerProblem] = useState<Why | null>(null);
  // Answered, and not yet taken by the run: by the name of what was answered.
  const [answered, setAnswered] = useState<Record<string, "approve" | "reject">>({});
  // The one the person is asked about once more before it is let through.
  const [asking, setAsking] = useState<string | null>(null);
  const [said, setSaid] = useState("");
  const [busy, setBusy] = useState(false);
  const acting = useRef(false);
  const looking = useRef(false);
  const latest = useRef(0);
  const title = useRef<HTMLHeadingElement>(null);
  // The keyboard was brought here by an answer: when nothing waits any more and this goes, it is
  // left at the run's title, not nowhere.
  const keys = useRef(false);
  useEffect(
    () => () => {
      if (keys.current) document.getElementById("run-title")?.focus();
    },
    [],
  );

  const look = useCallback(
    async (after = false) => {
      // One look at a time: a look that has not come back is not asked for again. After an
      // answer it is, and of two looks what the later one found stands.
      if (looking.current && !after) return;
      looking.current = true;
      const mine = ++latest.current;
      try {
        const found = await backend.held(directory);
        if (mine !== latest.current) return;
        setListed(found);
        setListProblem(null);
        setEmpty((before) => (found.held.length === 0 ? before + 1 : 0));
        // What is no longer listed was taken by the run: its answer is not kept for another of that name.
        setAnswered((before) => {
          const names = new Set(found.held.map((thing) => thing.name));
          const still = Object.fromEntries(Object.entries(before).filter(([name]) => names.has(name)));
          return Object.keys(still).length === Object.keys(before).length ? before : still;
        });
        setAsking((name) => (name !== null && found.held.some((thing) => thing.name === name) ? name : null));
      } catch (error) {
        if (mine === latest.current) setListProblem(whyOf(error));
      } finally {
        if (mine === latest.current) looking.current = false;
      }
    },
    [backend, directory],
  );

  useEffect(() => {
    // A run that does not go on holds nothing that can be answered: it is not asked about.
    if (!going) return;
    void look();
    const again = window.setInterval(() => void look(), LOOK_EVERY);
    return () => window.clearInterval(again);
  }, [going, look]);

  const answer = async (thing: HeldThing, how: "approve" | "reject", from: HTMLElement) => {
    if (acting.current || !going || answered[thing.name]) return;
    if (how === "approve" && !shownWhole(thing)) return;
    acting.current = true;
    setBusy(true);
    setAnswerProblem(null);
    // The button goes when it is answered: the keyboard is left at the title, not nowhere.
    const hadKeys = from.contains(document.activeElement);
    try {
      await backend.answerHeld(directory, thing.name, how);
      setAnswered((before) => ({ ...before, [thing.name]: how }));
      setAsking(null);
      setSaid(t(how === "approve" ? "run.held.answered.approve" : "run.held.answered.reject"));
      if (hadKeys) {
        keys.current = true;
        title.current?.focus();
      }
    } catch (error) {
      setAnswerProblem(whyOf(error));
    } finally {
      acting.current = false;
      setBusy(false);
      void look(true);
    }
  };

  const things = listed?.held ?? [];
  const inert = busy || !going;
  return (
    <section className="held" aria-labelledby="held-title">
      <h2 id="held-title" tabIndex={-1} ref={title} onBlur={() => (keys.current = false)}>
        {t("run.held.title")}
      </h2>
      <p className="hint">{tr("run.held.note", { name: <code lang="en">{AS}</code> })}</p>
      {/* One place that says what was answered, there from the first so that it is read out. */}
      <p className="sr-only" role="status">
        {said}
      </p>
      {listProblem ? <Problem problem={listProblem} /> : null}
      {answerProblem ? <Problem problem={answerProblem} /> : null}
      {!going ? <p className="hint">{t("run.held.not_going")}</p> : null}
      {listed && !listed.place ? <p className="hint">{t("run.held.noplace")}</p> : null}
      {listed && listed.place && things.length === 0 && empty >= 2 ? (
        <p className="hint">{tr("run.held.unlisted", { command: <code lang="en">{COMMAND}</code> })}</p>
      ) : null}
      <ul className="held-things">
        {things.map((thing) => {
          const done = answered[thing.name];
          const whole = shownWhole(thing);
          const what =
            thing.kind === "file"
              ? tr("run.held.file", {
                  name: <Said words={thing.file_out ?? "?"} />,
                  from: <Said words={thing.from ?? "?"} />,
                })
              : tr("run.held.message", {
                  from: <Said words={thing.from ?? "?"} />,
                  to: <Said words={thing.to ?? "?"} />,
                });
          const id = `held-${thing.name}`;
          return (
            <li key={thing.name} className="held-thing">
              <p className="held-what" id={id}>
                {what}
              </p>
              <dl className="held-about">
                {thing.kind === "file" ? (
                  <>
                    <dt>{t("run.held.kind")}</dt>
                    <dd>
                      <Said words={thing.type ?? "?"} />
                      {thing.size !== null && thing.size !== undefined ? `, ${bytes(thing.size)}` : null}
                    </dd>
                    {thing.thing ? (
                      <>
                        <dt>{t("run.held.thing")}</dt>
                        <dd>
                          <Said words={thing.thing} />
                        </dd>
                      </>
                    ) : null}
                  </>
                ) : thing.schema ? (
                  <>
                    <dt>{t("run.held.schema")}</dt>
                    <dd>
                      <Said words={thing.schema} />
                    </dd>
                  </>
                ) : null}
                <dt>{t("run.held.marks")}</dt>
                <dd>
                  {thing.labels.length === 0 && !thing.marks_cut
                    ? t("run.held.marks.none")
                    : thing.labels.map((mark, at) => (
                        <span key={`${at}-${mark}`}>
                          {at > 0 ? ", " : null}
                          <Said words={mark} />
                        </span>
                      ))}
                  {thing.marks_cut ? ` ${t("run.held.marks.cut")}` : null}
                </dd>
              </dl>
              {typeof thing.shown === "string" ? (
                <pre
                  className={whole ? "held-body whole" : "held-body"}
                  lang=""
                  tabIndex={0}
                  role="group"
                  aria-label={t(thing.kind === "file" ? "run.held.body.file" : "run.held.body")}
                >
                  {verbatim(thing.shown)}
                </pre>
              ) : null}
              {typeof thing.shown === "string" && whole ? (
                <p className="hint">
                  {t("run.held.size", {
                    lines: String(thing.shown.split("\n").length - (thing.shown.endsWith("\n") ? 1 : 0)),
                    letters: String([...thing.shown].length),
                  })}
                </p>
              ) : null}
              {!whole ? (
                <p className="hint">
                  {tr(thing.kind === "file" ? "run.held.unshown.file" : "run.held.unshown.message", {
                    command: <code lang="en">{COMMAND}</code>,
                  })}
                </p>
              ) : null}
              {done ? (
                <p className="hint">{t(done === "approve" ? "run.held.answered.approve" : "run.held.answered.reject")}</p>
              ) : asking === thing.name ? (
                <div className="actions held-sure">
                  <p id={`${id}-sure`}>{t("run.held.confirm")}</p>
                  <button
                    type="button"
                    id={`${id}-no`}
                    className={!going ? "inert" : undefined}
                    aria-disabled={busy}
                    aria-labelledby={`${id}-no ${id}`}
                    onClick={(pressed) => {
                      const within = pressed.currentTarget.closest("li");
                      setAsking(null);
                      // Back where the question was asked from.
                      window.setTimeout(() => within?.querySelector<HTMLElement>("button.held-let")?.focus(), 0);
                    }}
                  >
                    {t("run.held.confirm.no")}
                  </button>
                  <button
                    type="button"
                    id={`${id}-yes`}
                    className={!going ? "inert" : undefined}
                    aria-disabled={inert}
                    aria-labelledby={`${id}-yes ${id}`}
                    onClick={(pressed) => void answer(thing, "approve", pressed.currentTarget.parentElement ?? pressed.currentTarget)}
                  >
                    <Icon name="check" />
                    {t("run.held.confirm.yes")}
                  </button>
                </div>
              ) : (
                <div className="actions">
                  <button
                    type="button"
                    id={`${id}-reject`}
                    className={!going ? "inert" : undefined}
                    aria-disabled={inert}
                    aria-labelledby={`${id}-reject ${id}`}
                    onClick={(pressed) => void answer(thing, "reject", pressed.currentTarget)}
                  >
                    <Icon name="cross" />
                    {t("run.held.reject")}
                  </button>
                  {whole ? (
                    <button
                      type="button"
                      id={`${id}-let`}
                      className={!going ? "held-let inert" : "held-let"}
                      aria-disabled={inert}
                      aria-labelledby={`${id}-let ${id}`}
                      onClick={(pressed) => {
                        if (inert) return;
                        const within = pressed.currentTarget.closest("li");
                        setAsking(thing.name);
                        window.setTimeout(() => within?.querySelector<HTMLElement>(".held-sure button")?.focus(), 0);
                      }}
                    >
                      <Icon name="check" />
                      {t("run.held.approve")}
                    </button>
                  ) : null}
                </div>
              )}
            </li>
          );
        })}
      </ul>
      {listed && listed.more > 0 ? <p className="hint">{t("run.held.more")}</p> : null}
      {things.length > 0 ? (
        <p className="hint">{tr("run.held.other", { command: <code lang="en">{COMMAND}</code> })}</p>
      ) : null}
    </section>
  );
}
