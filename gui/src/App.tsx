import { useCallback, useEffect, useRef, useState } from "react";

import type { Backend, CloseAsked, Model, Profile, Tools } from "./backend/types";
import { t, useLocale, verbatim } from "./i18n";
import { after, asked, endedWell, fresh, type Run } from "./run/state";
import { About } from "./ui/About";
import { Models } from "./ui/Models";
import { useFetching } from "./ui/fetching";
import { Dialog } from "./ui/Dialog";
import { day } from "./ui/format";
import { Icon } from "./ui/Icon";
import { NewRun, profileWords } from "./ui/NewRun";
import { lastPart, readRecent, withRecent, withoutRecent, writeRecent, type Recent } from "./ui/recent";
import { Problem, whyOf, type Why } from "./ui/Problem";
import { RunView } from "./ui/RunView";

const NO_NOTES: Record<string, string> = {};

type View = { is: "new" } | { is: "models" } | { is: "about" } | { is: "run"; directory: string };

const NO_TOOLS: Tools = { pscript: null, pscript_run: null, version: null };

export default function App({ backend }: { backend: Backend }) {
  useLocale();
  const [tools, setTools] = useState<Tools | null>(null);
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [loadFailed, setLoadFailed] = useState<Why | null>(null);
  // What the person wrote to each run, by the name it was given: kept while the window is open.
  const [notes, setNotes] = useState<Record<string, Record<string, string>>>({});
  // The catalog of models: kept by the shell, shown here.
  const [models, setModels] = useState<Model[]>([]);
  // A fetch of a model's file is followed here, whichever page is shown.
  const fetching = useFetching(backend, setModels);
  // Why a run could not be begun, by its directory: said on its page, whenever that is looked at.
  const [notBegun, setNotBegun] = useState<Record<string, Why>>({});
  // A new run's page is made anew once its run is made: until then what was chosen in it is kept.
  const [wizard, setWizard] = useState(0);
  // Asked to close with something going on: what it is, and whether the person has said to close.
  const [closing, setClosing] = useState<{ why: CloseAsked; going: boolean } | null>(null);
  const [recent, setRecent] = useState<Recent[]>(() => readRecent());
  const [view, setView] = useState<View>({ is: "new" });
  // Every run this window has begun, by its directory: kept while another page is looked at.
  const [runs, setRuns] = useState<Record<string, Run>>({});
  const main = useRef<HTMLElement>(null);

  const load = useCallback(
    async (found: Tools) => {
      setTools(found);
      setLoadFailed(null);
      if (found.pscript === null) {
        setProfiles([]);
        return;
      }
      try {
        setProfiles(await backend.profiles());
      } catch (error) {
        setProfiles([]);
        setLoadFailed(whyOf(error));
      }
    },
    [backend],
  );

  useEffect(() => {
    backend
      .tools()
      .then(load)
      .catch(() => void load(NO_TOOLS));
  }, [backend, load]);

  useEffect(() => writeRecent(recent), [recent]);

  // Ctrl+N or Cmd+N: a new run, from anywhere.
  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && !event.shiftKey && !event.altKey && event.key.toLowerCase() === "n") {
        event.preventDefault();
        setView({ is: "new" });
      }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);

  // A page that was gone to begins at its heading, for the keyboard and for a reader of the screen.
  const first = useRef(true);
  useEffect(() => {
    // Not as the window opens: then the keyboard begins at the top, as in any window.
    if (first.current) {
      first.current = false;
      return;
    }
    // And at its top: not where the page before it was scrolled to.
    if (main.current) {
      main.current.scrollTop = 0;
      main.current.focus({ preventScroll: true });
      main.current.scrollIntoView?.({ block: "start" });
    }
  }, [view]);

  // Asked again while the runs are being ended, it goes on ending them.
  useEffect(
    () => backend.onCloseAsked((why) => setClosing((now) => (now?.going ? now : { why, going: false }))),
    [backend],
  );
  const keepOpen = () => {
    setClosing(null);
    void backend.keepOpen().catch(() => undefined);
  };
  // The catalog is told again when a model's file has been read whole.
  useEffect(() => backend.onModels(setModels), [backend]);

  // What may be fetched is asked whenever the models are shown: the policy is another's to change.
  const lookAtFetching = fetching.look;
  useEffect(() => {
    if (view.is === "models") lookAtFetching();
  }, [lookAtFetching, view.is]);

  useEffect(() => {
    let current = true;
    backend
      .listModels()
      .then((found) => {
        if (current) setModels(found);
      })
      .catch(() => undefined);
    return () => {
      current = false;
    };
    // Asked for again whenever the models are about to be shown or chosen from: a file may have gone.
  }, [backend, view.is === "models" || view.is === "new"]);

  const begin = useCallback(
    async (directory: string) => {
      setRuns((all) => ({ ...all, [directory]: fresh("starting", Date.now()) }));
      setNotBegun(({ [directory]: _gone, ...rest }) => rest);
      try {
        await backend.begin(directory, (told) => {
          setRuns((all) => ({ ...all, [directory]: after(all[directory] ?? fresh("starting"), told, Date.now()) }));
        });
      } catch (error) {
        setRuns((all) => ({ ...all, [directory]: fresh("ready") }));
        setNotBegun((all) => ({ ...all, [directory]: whyOf(error) }));
      }
    },
    [backend],
  );

  const made = (directory: string, profile: string, andBegin: boolean) => {
    setRecent((list) => withRecent(list, { directory, profile, at: Date.now() }));
    setView({ is: "run", directory });
    setWizard((n) => n + 1);
    if (andBegin) void begin(directory);
  };

  const ask = async (directory: string, what: "end" | "stop") => {
    if (what === "end") await backend.askToEnd(directory);
    else await backend.fullStop(directory);
    setRuns((all) => ({ ...all, [directory]: asked(all[directory] ?? fresh()) }));
  };

  const forget = (directory: string) => {
    setRecent((list) => withoutRecent(list, directory));
    setView({ is: "new" });
  };

  const current = view.is === "run" ? view.directory : null;

  return (
    <div className="app">
      <a className="skip" href="#main">
        {t("app.skip")}
      </a>
      <nav className="sidebar" aria-label={t("app.nav")}>
        <div className="brand">
          <span className="brand-name">Palimpsests Scriptor</span>
        </div>
        <button
          type="button"
          className={view.is === "new" ? "primary new current" : "primary new"}
          aria-current={view.is === "new" ? "page" : undefined}
          aria-keyshortcuts="Control+N Meta+N"
          title={t("app.new.keys")}
          onClick={() => setView({ is: "new" })}
        >
          <Icon name="plus" />
          {t("app.new")}
        </button>
        <h2 className="sidebar-title">{t("app.runs")}</h2>
        {recent.length === 0 ? (
          <p className="empty">{t("app.runs.none")}</p>
        ) : (
          <ul className="runs">
            {recent.map((one) => {
              const run = runs[one.directory];
              const status = run?.status ?? "ready";
              const mark = status === "ready" ? null : status === "ended" ? (endedWell(run?.code ?? null) ? "check" : "cross") : status === "ending" ? "pause" : "play";
              const profile = profiles.find((known) => known.name === one.profile);
              return (
                <li key={one.directory}>
                  <button
                    type="button"
                    className={one.directory === current ? "run-link current" : "run-link"}
                    aria-current={one.directory === current ? "page" : undefined}
                    onClick={() => setView({ is: "run", directory: one.directory })}
                  >
                    {/* How it stands comes first, where a long name cannot push it out of sight. */}
                    <span className="run-link-name">
                      {mark ? (
                        <span className={`run-mark ${mark}`}>
                          <Icon name={mark} />
                          <span className="sr-only">{t(`run.status.${status}`)}: </span>
                        </span>
                      ) : null}
                      {verbatim(lastPart(one.directory))}
                    </span>
                    <span className="run-link-about">
                      {profile ? profileWords(profile).title : verbatim(one.profile)} · {day(one.at)}
                    </span>
                  </button>
                </li>
              );
            })}
          </ul>
        )}
        <div className="sidebar-foot">
          <button
            type="button"
            className={view.is === "models" ? "ghost current" : "ghost"}
            aria-current={view.is === "models" ? "page" : undefined}
            onClick={() => setView({ is: "models" })}
          >
            <Icon name="shield" />
            {t("app.models")}
            <span className="count">{models.length}</span>
          </button>
          <button
            type="button"
            className={view.is === "about" ? "ghost current" : "ghost"}
            aria-current={view.is === "about" ? "page" : undefined}
            onClick={() => setView({ is: "about" })}
          >
            <Icon name="info" />
            {t("app.about")}
            {tools && (tools.pscript === null || tools.pscript_run === null) ? (
              <span className="badge">
                <Icon name="warn" />
                <span className="sr-only">{t("app.about.attention")}</span>
              </span>
            ) : null}
          </button>
        </div>
      </nav>

      <main id="main" ref={main} tabIndex={-1}>
        {!backend.real ? (
          <p className="notice warn standin" role="note">
            <Icon name="info" />
            <span>{t("app.standin")}</span>
          </p>
        ) : null}
        {tools === null ? (
          <p className="empty">{t("app.loading")}</p>
        ) : view.is === "models" ? (
          <Models backend={backend} models={models} onModels={setModels} fetching={fetching} />
        ) : view.is === "about" ? (
          <About backend={backend} tools={tools} onTools={(found) => void load(found)} />
        ) : view.is === "run" ? (
          <RunView
            key={view.directory}
            backend={backend}
            directory={view.directory}
            run={runs[view.directory] ?? fresh()}
            notes={notes[view.directory] ?? NO_NOTES}
            onNote={(name, words) => setNotes((all) => ({ ...all, [view.directory]: { ...all[view.directory], [name]: words } }))}
            takesText={profiles.find((one) => one.name === recent.find((run) => run.directory === view.directory)?.profile)?.takes_text === true}
            notBegun={notBegun[view.directory] ?? null}
            onBegin={() => begin(view.directory)}
            onAskToEnd={() => ask(view.directory, "end")}
            onFullStop={() => ask(view.directory, "stop")}
            onSetGoing={() => backend.setGoing(view.directory)}
            onForget={() => forget(view.directory)}
          />
        ) : null}
        {/* The new run's page is kept while another is looked at, so that what was chosen in it is not lost. */}
        {tools !== null ? (
          <div hidden={view.is !== "new"}>
            {loadFailed ? <Problem problem={loadFailed} /> : null}
            {tools.pscript === null || tools.pscript_run === null ? (
              <div className="notice warn" role="status">
                <Icon name="warn" />
                <div>
                  <p>{t("app.tools.missing")}</p>
                  <button type="button" onClick={() => setView({ is: "about" })}>
                    {t("app.tools.go")}
                  </button>
                </div>
              </div>
            ) : null}
            <NewRun key={wizard} backend={backend} tools={tools} profiles={profiles} models={models} onModels={setModels} onMade={made} />
          </div>
        ) : null}
      </main>

      {closing ? (
        <Dialog
          title={t(closing.why.runs > 0 ? (closing.why.fetching ? "close.title.both" : "close.title") : "close.title.fetch")}
          describedBy="close-what"
          onClose={() => (closing.going ? undefined : keepOpen())}
          actions={
            <>
              <button type="button" autoFocus disabled={closing.going} onClick={keepOpen}>
                {t("close.cancel")}
              </button>
              <button
                type="button"
                className="danger"
                disabled={closing.going}
                onClick={() => {
                  setClosing({ ...closing, going: true });
                  void backend.closeAnyway().catch(() => setClosing(null));
                }}
              >
                {closing.why.runs > 0
                  ? t(closing.going ? "close.closing" : "close.confirm")
                  : t(closing.going ? "close.closing.fetch" : "close.confirm.fetch")}
              </button>
            </>
          }
        >
          <div id="close-what">
            {closing.why.runs > 0 ? (
              <>
                <p>{t("close.what")}</p>
                <p className="hint">{t("close.left")}</p>
              </>
            ) : null}
            {/* A fetch that ended while the question stood is no longer there to lose. */}
            {closing.why.fetching ? (
              <p id="close-fetch">{t(fetching.going ? "close.fetch" : "close.fetch.ended")}</p>
            ) : null}
          </div>
        </Dialog>
      ) : null}
    </div>
  );
}
