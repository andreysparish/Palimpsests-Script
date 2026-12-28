import { useState } from "react";

import type { Backend, Tools } from "../backend/types";
import { LOCALES, hasLocaleOverride, getLocale, localeName, setLocale, t, useLocale, verbatim } from "../i18n";
import { Icon } from "./Icon";
import { Problem, whyOf, type Why } from "./Problem";

interface Props {
  backend: Backend;
  tools: Tools;
  onTools: (tools: Tools) => void;
}

/** Where the programs are, which language the window speaks, and what the window does and does not do. */
export function About({ backend, tools, onTools }: Props) {
  useLocale();
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<Why | null>(null);

  // The shell asks where the program is, in the system's own dialog: the page says only which of the two.
  const ask = async (found: () => Promise<Tools | null>) => {
    setBusy(true);
    setProblem(null);
    try {
      const now = await found();
      if (now !== null) onTools(now);
    } catch (error) {
      setProblem(whyOf(error));
    } finally {
      setBusy(false);
    }
  };

  const programs: ["pscript" | "pscript_run", string | null][] = [
    ["pscript", tools.pscript],
    ["pscript_run", tools.pscript_run],
  ];

  return (
    <section className="page about" aria-labelledby="about-title">
      <header className="page-head">
        <h1 id="about-title">{t("about.title")}</h1>
        <p className="lede">{t("about.lede")}</p>
      </header>

      <h2>{t("about.programs")}</h2>
      <p className="hint">{t("about.programs.hint")}</p>
      {problem ? <Problem problem={problem} /> : null}
      <ul className="rows">
        {programs.map(([which, where]) => (
          <li key={which} className="row">
            <div className="row-text">
              <span className="row-label">
                <code>{which === "pscript" ? "pscript" : "pscript-run"}</code> — {t(`about.program.${which}`)}
              </span>
              <span className={where ? "row-value path" : "row-value missing"}>
                {where ? (
                  verbatim(where)
                ) : (
                  <>
                    <Icon name="warn" /> {t("about.program.missing")}
                  </>
                )}
              </span>
            </div>
            <div className="row-actions">
              <button type="button" disabled={busy} onClick={() => void ask(() => backend.chooseProgram(which))}>
                {t("about.program.choose")}
                <span className="sr-only"> — {which === "pscript" ? "pscript" : "pscript-run"}</span>
              </button>
            </div>
          </li>
        ))}
      </ul>
      <p className="hint">
        {tools.version ? t("about.version", { version: tools.version }) : t("about.version.none")}{" "}
        <button type="button" className="link" disabled={busy} onClick={() => void ask(() => backend.resetTools())}>
          {t("about.programs.again")}
        </button>
      </p>
      {tools.pscript === null || tools.pscript_run === null ? (
        <div className="notice warn" role="status">
          <Icon name="info" />
          <div>
            <p>{t("about.install")}</p>
            <pre className="said" lang="en">pip install palimpsests-script{"\n"}cargo build --release --bins   # kernel/</pre>
          </div>
        </div>
      ) : null}

      <h2>{t("about.language")}</h2>
      <div className="row">
        <div className="row-text">
          <label className="row-label" htmlFor="about-language">
            {t("about.language.label")}
          </label>
        </div>
        <div className="row-actions">
          <select
            id="about-language"
            value={hasLocaleOverride() ? getLocale() : ""}
            onChange={(event) => setLocale(event.target.value === "" ? null : event.target.value)}
          >
            <option value="">{t("about.language.system")}</option>
            {LOCALES.map((tag) => (
              <option key={tag} value={tag} lang={tag}>
                {localeName(tag)}
              </option>
            ))}
          </select>
        </div>
      </div>

      <h2>{t("about.does")}</h2>
      <ul className="plain">
        <li>{t("about.does.1")}</li>
        <li>{t("about.does.2")}</li>
        <li>{t("about.does.3")}</li>
      </ul>
      <h2>{t("about.does_not")}</h2>
      <ul className="plain">
        <li>{t("about.does_not.1")}</li>
        <li>{t("about.does_not.2")}</li>
        <li>{t("about.does_not.3")}</li>
      </ul>
    </section>
  );
}
