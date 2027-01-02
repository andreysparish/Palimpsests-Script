import type { ReactNode } from "react";
import { useCallback, useEffect, useRef, useState } from "react";
import type { Backend, Rules as Told } from "../backend/types";
import { getLocale, t, tr, useLocale } from "../i18n";
import { bytes } from "./format";
import { Problem, Said, type Why, whyOf } from "./Problem";

interface Props {
  backend: Backend;
  directory: string;
}

interface AskedProps {
  /** The line that opens it. */
  title: string;
  /** Asks for the rules: each time it is opened, and again when what they are of changes while it is open. */
  ask: () => Promise<Told>;
  /** What the rules are of, as a text: when it is another, what is shown is of something else. */
  of: string;
  /** They are of a session that is not made yet. */
  before?: boolean;
}

/** The counts a policy can stop an actor by, which this page has words for. */
const COUNTS = new Set([
  "messages",
  "steps",
  "tool_calls",
  "searches",
  "queries",
  "board_patches",
  "board_reads",
  "signals",
  "stop_requests",
  "denials",
  "things",
  "files_out",
]);
const LEVELS = new Set(["pause", "stop", "switch", "emergency"]);

/** Names one after another, each shown as what a policy named. */
function names(list: string[]): ReactNode {
  if (list.length === 0) return t("rules.nobody");
  return list.map((name, at) => (
    <span key={`${at}-${name}`}>
      {at > 0 ? ", " : null}
      <Said words={name} />
    </span>
  ));
}

/** What is done to an actor that is stopped, in words; a level this page does not know, as it is named. */
function level(name: string): ReactNode {
  return LEVELS.has(name) ? t(`rules.level.${name}`) : <Said words={name} />;
}

/** What is counted, in words; a count this page does not know, as it is named. */
function count(name: string | null): ReactNode {
  return name !== null && COUNTS.has(name) ? t(`rules.budget.${name}`) : <Said words={name ?? "?"} />;
}

/** A time in milliseconds as seconds, written as the language writes a number. */
function seconds(ms: number): string {
  return new Intl.NumberFormat(getLocale(), { maximumFractionDigits: 3 }).format(ms / 1000);
}

/** What a rule says besides: each part a sentence of its own, after the rule. */
function also(parts: (ReactNode | null)[]): ReactNode {
  return parts.filter((part) => part !== null).map((part, at) => <span key={at}> {part}</span>);
}

/** The rules themselves, in words: shown as they were told, and nothing is decided by them. */
export function RulesShown({ told, before = false }: { told: Told; before?: boolean }) {
  useLocale();
  const group = (title: string, lines: ReactNode[], note?: string) =>
    lines.length === 0 ? null : (
      <section>
        <h3>{t(title)}</h3>
        <ul className="plain">
          {lines.map((line, at) => (
            <li key={at}>{line}</li>
          ))}
        </ul>
        {note ? <p className="hint">{t(note)}</p> : null}
      </section>
    );

  const marks = (key: string, list: string[]) => (list.length === 0 ? null : tr(key, { marks: names(list) }));
  const waits = (hold: boolean) => (hold ? <strong>{t("rules.waits")}</strong> : null);
  const outside = (untrusted: boolean) => (untrusted ? t("rules.untrusted") : null);

  const nothing =
    [
      told.messages,
      told.boards,
      told.files_in,
      told.files_out,
      told.tools,
      told.searches,
      told.queries,
      told.things,
      told.signals,
      told.stop_requests,
      told.stops,
    ].every((kind) => kind.length === 0);
  // Not all of it is here: then what is not shown cannot be said not to be let.
  const cut = told.more > 0 || told.names_more > 0;

  return (
    <>
      <p className={cut ? "notice warn" : "hint"}>{t(cut ? "rules.cut" : before ? "rules.lede.before" : "rules.lede")}</p>
      {nothing ? <p>{t("rules.none")}</p> : null}
      {group(
        "rules.messages",
        told.messages.map((rule) => (
          <>
            {tr("rules.message", {
              from: names(rule.from),
              to: names(rule.to),
              schema: <Said words={rule.schema} />,
            })}
            {also([waits(rule.hold), marks("rules.not_with", rule.not_with), marks("rules.vouch", rule.vouch)])}
          </>
        )),
      )}
      {group(
        "rules.files_in",
        told.files_in.map((rule) => (
          <>
            {tr(rule.by ? "rules.file_in.made" : "rules.file_in", {
              types: names(rule.types),
              to: <Said words={rule.to} />,
              size: bytes(rule.max_bytes),
              by: <Said words={rule.by ?? ""} />,
              makes: <Said words={rule.makes ?? ""} />,
              made: bytes(rule.max_made_bytes ?? 0),
            })}
            {also([marks("rules.marked", rule.labels)])}
          </>
        )),
      )}
      {group(
        "rules.files_out",
        told.files_out.map((rule) => (
          <>
            {tr("rules.file_out", {
              actors: names(rule.actors),
              types: names(rule.types),
              size: bytes(rule.max_bytes),
            })}
            {also([waits(rule.hold), marks("rules.not_with", rule.not_with), marks("rules.vouch", rule.vouch)])}
          </>
        )),
      )}
      {group(
        "rules.boards",
        told.boards.map((rule) => (
          <>
            {tr(rule.mode === "latest" ? "rules.board.latest" : "rules.board", {
              area: <Said words={rule.area} />,
              writers: names(rule.writers),
              readers: names(rule.readers),
            })}
          </>
        )),
      )}
      {group(
        "rules.tools",
        [
          ...told.tools.map((rule) => (
            <>
              {tr("rules.tool", { actors: names(rule.actors), tool: <Said words={rule.tool} /> })}
              {also([outside(rule.returns_untrusted)])}
            </>
          )),
          ...told.searches.map((rule) => (
            <>
              {tr("rules.search", {
                actors: names(rule.actors),
                collection: <Said words={rule.collection} />,
                n: String(rule.max_passages),
              })}
              {also([outside(rule.returns_untrusted), marks("rules.marked", rule.labels)])}
            </>
          )),
          ...told.queries.map((rule) => (
            <>
              {rule.query === null
                ? tr("rules.query.free", {
                    actors: names(rule.actors),
                    source: <Said words={rule.source} />,
                    n: String(rule.max_rows),
                  })
                : tr("rules.query", {
                    actors: names(rule.actors),
                    source: <Said words={rule.source} />,
                    query: <Said words={rule.query} />,
                    n: String(rule.max_rows),
                  })}
              {also([
                rule.query === null ? t("rules.query.unread") : null,
                marks("rules.query.given", rule.params),
                rule.returns_untrusted ? t("rules.untrusted") : t("rules.query.trusted"),
                marks("rules.marked", rule.labels),
                rule.not_with.length === 0 ? t("rules.query.anyone") : marks("rules.not_with", rule.not_with),
              ])}
              {rule.query !== null ? (
                <>
                  <span> {t("rules.query.asks")}</span>
                  <pre className="said" lang="" tabIndex={0}>
                    {rule.sql ?? ""}
                  </pre>
                </>
              ) : null}
            </>
          )),
          ...told.things.map((rule) => (
            <>
              {tr("rules.thing", {
                actors: names(rule.actors),
                types: names(rule.types),
                size: bytes(rule.max_bytes),
              })}
            </>
          )),
        ],
        told.tools.length > 0 ? "rules.outside" : undefined,
      )}
      {group(
        "rules.stops",
        [
          ...told.stops.map((rule) => {
            // Every actor, each counted by itself: only the one that goes over is stopped.
            const target = rule.target === "@all" ? t("rules.all") : <Said words={rule.target} />;
            return (
              <>
                {rule.signal
                  ? tr("rules.stop.signal", {
                      target,
                      level: level(rule.level),
                      signal: <Said words={rule.signal} />,
                    })
                  : tr("rules.stop.budget", {
                      target,
                      level: level(rule.level),
                      over: String(rule.over),
                      budget: count(rule.budget),
                      seconds: seconds(rule.window_ms),
                    })}
              </>
            );
          }),
          ...told.signals.map((rule) => (
            <>{tr("rules.signal", { from: names(rule.from), signal: <Said words={rule.signal} /> })}</>
          )),
          ...told.stop_requests.map((rule) => (
            <>
              {tr("rules.stop_request", {
                from: names(rule.from),
                targets: names(rule.targets),
                levels: rule.levels.map((name, at) => (
                  <span key={name}>
                    {at > 0 ? ", " : null}
                    {level(name)}
                  </span>
                )),
              })}
            </>
          )),
        ],
        told.signals.length + told.stop_requests.length > 0 ? "rules.outside" : undefined,
      )}
      <p className="hint">
        {tr("rules.digest", { digest: <code lang="en">{told.digest.slice(0, 16)}</code> })} {t(before ? "rules.always.before" : "rules.always")}
      </p>
    </>
  );
}

/**
 * What the session's policy lets, in words: who may send what to whom,
 * what comes in and goes out as files, what waits for a person, what is
 * kept, and what stops whom. It is the policy the session carries, read
 * by the program that makes sessions as the kernel reads it; this page
 * shows it and decides nothing by it. It is asked for each time it is
 * opened.
 */
export function Rules({ backend, directory }: Props) {
  return <RulesAsked title="rules.title" ask={() => backend.rules(directory)} of={directory} />;
}

/** The rules of something, asked for when they are opened: of a session, or of one that would be made. */
export function RulesAsked({ title, ask: asked, of, before = false }: AskedProps) {
  useLocale();
  const [told, setTold] = useState<Told | null>(null);
  const [problem, setProblem] = useState<Why | null>(null);
  const [open, setOpen] = useState(false);
  // Of two askings, what the later one was told stands, whichever comes back last.
  const latest = useRef(0);
  const asker = useRef(asked);
  asker.current = asked;

  const ask = useCallback(async () => {
    const mine = ++latest.current;
    setProblem(null);
    try {
      const rules = await asker.current();
      if (mine === latest.current) setTold(rules);
    } catch (error) {
      if (mine !== latest.current) return;
      setTold(null);
      setProblem(whyOf(error));
    }
  }, []);

  // What was shown was of something else: it is not left standing while the new is asked for.
  useEffect(() => {
    latest.current += 1;
    setTold(null);
    setProblem(null);
    if (open) void ask();
  }, [of, open, ask]);

  return (
    <details
      className="about-run rules"
      onToggle={(event) => setOpen(event.currentTarget.open)}
    >
      <summary>{t(title)}</summary>
      {problem ? (
        <>
          <Problem problem={problem} />
          <p>
            <button
              type="button"
              onClick={(pressed) => {
                // The button goes while they are read: the keyboard is left at the line that opens them.
                pressed.currentTarget.closest("details")?.querySelector("summary")?.focus();
                void ask();
              }}
            >
              {t("rules.again")}
            </button>
          </p>
        </>
      ) : null}
      {told === null && problem === null ? (
        <p className="hint" role="status">
          {t(before ? "rules.asking.before" : "rules.asking")}
        </p>
      ) : null}
      {told ? (
        <RulesShown told={told} before={before} />
      ) : null}
    </details>
  );
}
