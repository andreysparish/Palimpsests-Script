import { useEffect, useId, useState } from "react";

import type { Backend, Model, Profile, Tools } from "../backend/types";
import { t, tn, useLocale, verbatim } from "../i18n";
import { Icon } from "./Icon";
import { addModels } from "./Models";
import { Problem, Said, whyOf, type Why } from "./Problem";
import { bytes } from "./format";
import { lastPart } from "./recent";
import { RulesAsked } from "./Rules";
import { askedOf, fitting, picked as pickedInto, REMEMBERS, slotsOf, type Picks, wantedOf } from "./slots";

interface Props {
  backend: Backend;
  tools: Tools;
  profiles: Profile[];
  /** The catalog of models, and what to do when it changes. */
  models: Model[];
  onModels: (models: Model[]) => void;
  /** A run was made: go to it, and begin it if asked to. */
  onMade: (directory: string, profile: string, begin: boolean) => void;
}

/** A profile's name and what it is for, in the chosen language if the catalogs know the profile. */
export function profileWords(profile: Profile): { title: string; about: string; translated: boolean } {
  const title = t(`profile.${profile.name}.title`);
  const about = t(`profile.${profile.name}.about`);
  const known = title !== `profile.${profile.name}.title` && about !== `profile.${profile.name}.about`;
  // A profile the catalogs do not know is shown in its own words.
  return known ? { title, about, translated: true } : { title: verbatim(profile.name), about: verbatim(profile.about), translated: false };
}

export function NewRun({ backend, tools, profiles, models, onModels, onMade }: Props) {
  useLocale();
  const [name, setName] = useState<string | null>(null);
  const [directory, setDirectory] = useState("");
  // Whether the place is still the one suggested: then it follows the profile chosen.
  const [suggested, setSuggested] = useState(true);
  const [picks, setPicks] = useState<Picks>({});
  const [refused, setRefused] = useState<string[]>([]);
  const [adding, setAdding] = useState(false);
  // Whether the run is to remember what was said before: not unless the person says so.
  const [remember, setRemember] = useState(false);
  // Whether each file waits for the person before it is written out: not unless the person says so.
  const [askOut, setAskOut] = useState(false);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState<Why | null>(null);
  const group = useId();

  const profile = profiles.find((one) => one.name === name) ?? null;
  const ready = tools.pscript !== null && tools.pscript_run !== null;

  useEffect(() => {
    if (!profile || !suggested) return;
    let current = true;
    backend
      .suggestPlace(profile.name)
      .then((place) => {
        if (current) setDirectory(place);
      })
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, [backend, profile, suggested]);

  // Models are added to the catalog from here too, without leaving what was chosen.
  const add = async () => {
    setFailed(null);
    setAdding(true);
    try {
      setRefused(await addModels(backend, onModels));
    } catch (error) {
      setFailed(whyOf(error));
    } finally {
      setAdding(false);
    }
  };

  // What was chosen was chosen for one profile's places: another profile begins with none.
  const pick = (to: string | null) => {
    setName(to);
    setPicks({});
    // And is not made to remember unless the person says so for it.
    setRemember(false);
    setAskOut(false);
  };

  const place = async () => {
    const picked = await backend.chooseDirectory().catch(() => null);
    if (picked !== null) {
      setDirectory(picked);
      setSuggested(false);
    }
  };

  const wanted = wantedOf(profile, directory, picks, models, remember, askOut);
  const problem = "problem" in wanted ? wanted.problem : null;

  const make = async (begin: boolean) => {
    if ("problem" in wanted || busy) return;
    setBusy(true);
    setFailed(null);
    try {
      await backend.make(wanted);
      onMade(wanted.directory, wanted.profile, begin);
    } catch (error) {
      setFailed(whyOf(error));
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="page new-run" aria-labelledby="new-title">
      <header className="page-head">
        <h1 id="new-title">{t("new.title")}</h1>
        <p className="lede">{t("new.lede")}</p>
      </header>

      <ol className="steps">
        <li className="step">
          <h2>
            <span className="step-number" aria-hidden="true">1</span>
            {t("new.step.profile")}
          </h2>
          <div className="cards" role="radiogroup" aria-label={t("new.step.profile")}>
            {profiles.map((one) => {
              const words = profileWords(one);
              const picked = one.name === name;
              return (
                <label key={one.name} className={picked ? "card picked" : "card"}>
                  <input
                    type="radio"
                    name={group}
                    value={one.name}
                    checked={picked}
                    aria-labelledby={`${group}-${one.name}-title`}
                    aria-describedby={`${group}-${one.name}-about`}
                    onChange={() => {
                      pick(one.name);
                      setFailed(null);
                    }}
                  />
                  <span className="card-title" id={`${group}-${one.name}-title`} lang={words.translated ? undefined : "en"}>
                    {words.title}
                  </span>
                  <span className="card-about" id={`${group}-${one.name}-about`} lang={words.translated ? undefined : "en"}>
                    {words.about}
                  </span>
                  <span className="chips">
                    {one.takes_files ? <span className="chip">{t("new.chip.files")}</span> : null}
                    {one.models.vision ? <span className="chip">{t("new.chip.vision")}</span> : null}
                    {one.models.speech ? <span className="chip">{t("new.chip.speech")}</span> : null}
                    <span className="chip quiet" lang="en">
                      {one.actors.map(verbatim).join(" · ")}
                    </span>
                  </span>
                </label>
              );
            })}
          </div>
        </li>

        <li className={profile ? "step" : "step waiting"}>
          <h2>
            <span className="step-number" aria-hidden="true">2</span>
            {t("new.step.models")}
          </h2>
          <p className="hint">{t("new.models.hint")}</p>
          {profile ? (
            <>
              <ul className="rows">
                {slotsOf(profile).map((slot) => {
                  const fits = fitting(slot, models);
                  const picked = fits.some((model) => model.path === picks[slot.key]) ? (picks[slot.key] ?? "") : "";
                  const id = `${group}-slot-${slot.key}`;
                  return (
                    <li key={slot.key} className="row">
                      <div className="row-text">
                        <label className="row-label" htmlFor={id}>
                          {slot.actor ? (
                            <>
                              <span className="chip quiet" lang="en">
                                {verbatim(slot.actor)}
                              </span>{" "}
                            </>
                          ) : null}
                          {t(slot.actor ? `new.slot.${slot.label}` : `new.slot.${slot.label}.alone`)}
                        </label>
                        {fits.length === 0 ? (
                          <span className="row-value" id={`${id}-none`}>
                            {t(`new.slot.none.${slot.takes}`)}
                          </span>
                        ) : null}
                      </div>
                      <div className="row-actions">
                        <select
                          id={id}
                          value={picked}
                          aria-describedby={fits.length === 0 ? `${id}-none` : undefined}
                          onChange={(event) => setPicks((now) => pickedInto(profile, now, slot.key, event.target.value || null))}
                        >
                          <option value="">{slot.label === "projector" ? t("new.slot.no_projector") : t("new.model.toy")}</option>
                          {fits.map((model) => (
                            <option key={model.path} value={model.path}>
                              {verbatim(model.name)} · {verbatim(lastPart(model.path))} · {bytes(model.bytes)}
                            </option>
                          ))}
                        </select>
                      </div>
                    </li>
                  );
                })}
              </ul>
              <div className="actions">
                <button type="button" disabled={adding} onClick={() => void add()}>
                  <Icon name="plus" />
                  {t("models.add")}
                </button>
                <span className="hint">{t("new.models.catalog")}</span>
              </div>
              {refused.length > 0 ? (
                <div className="notice warn" role="status">
                  <Icon name="warn" />
                  <div>
                    <p>{tn("models.refused", refused.length)}</p>
                    <ul className="plain">
                      {refused.map((why, at) => (
                        <li key={at}>
                          <Said words={why} />
                        </li>
                      ))}
                    </ul>
                  </div>
                </div>
              ) : null}
            </>
          ) : (
            <p className="hint">{t("new.models.first")}</p>
          )}
          {/* A run that can remember is asked whether it should: each file by itself, unless the person says.
              What it costs is said the same whether on or off, so that it is read before it is turned on. */}
          {profile?.takes_files && profile.remembers ? (
            <div className="row remember">
              <div className="row-text">
                <label className="toggle" htmlFor={`${group}-remember`}>
                  <input
                    id={`${group}-remember`}
                    type="checkbox"
                    checked={remember}
                    aria-describedby={`${group}-remember-hint`}
                    onChange={(event) => setRemember(event.target.checked)}
                  />
                  {t("new.remember.label")}
                </label>
                <span className="row-value" id={`${group}-remember-hint`}>
                  {t("new.remember.hint", { actor: profile.remembers, n: String(REMEMBERS) })}
                </span>
              </div>
            </div>
          ) : null}
          {/* A run that writes files out is asked whether each is to wait for the person first. */}
          {profile?.takes_files && profile.asks_out ? (
            <div className="row ask-out">
              <div className="row-text">
                <label className="toggle" htmlFor={`${group}-ask-out`}>
                  <input
                    id={`${group}-ask-out`}
                    type="checkbox"
                    checked={askOut}
                    aria-describedby={`${group}-ask-out-hint`}
                    onChange={(event) => setAskOut(event.target.checked)}
                  />
                  {t("new.ask_out.label")}
                </label>
                <span className="row-value" id={`${group}-ask-out-hint`}>
                  {t("new.ask_out.hint")}
                </span>
              </div>
            </div>
          ) : null}
          {/* What a session made this way may do, before it is made: as it is asked to be above. */}
          {profile ? (
            <RulesAsked
              title="rules.title.before"
              before
              ask={() => backend.rulesOfProfile(askedOf(profile, remember, askOut))}
              // Another program chosen to make sessions with may say otherwise: it is asked anew.
              of={JSON.stringify([tools.pscript, tools.version, askedOf(profile, remember, askOut)])}
            />
          ) : null}
        </li>

        <li className={profile ? "step" : "step waiting"}>
          <h2>
            <span className="step-number" aria-hidden="true">3</span>
            {t("new.step.place")}
          </h2>
          <p className="hint">{t("new.place.hint")}</p>
          {/* Where it is made is the folder suggested, or one chosen in the system's own dialog. */}
          <div className="row">
            <div className="row-text">
              <span className="row-label" id={`${group}-place`}>
                {t("new.place.label")}
              </span>
              <span className={directory ? "row-value path" : "row-value"} aria-labelledby={`${group}-place`}>
                {directory ? verbatim(directory) : t("new.place.none")}
              </span>
            </div>
            <div className="row-actions">
              <button type="button" disabled={!profile} onClick={() => void place()}>
                {t("new.place.choose")}
              </button>
            </div>
          </div>
        </li>
      </ol>

      <footer className="page-foot">
        {failed ? <Problem problem={failed} /> : null}
        {!ready ? (
          <p className="notice warn" role="status">
            <Icon name="warn" />
            <span>{t("new.problem.tools")}</span>
          </p>
        ) : null}
        <div className="actions">
          <button
            type="button"
            className="primary"
            disabled={!ready || problem !== null || busy}
            aria-describedby={ready && problem ? `${group}-problem` : undefined}
            onClick={() => void make(true)}
          >
            <Icon name="play" />
            {busy ? t("new.making") : t("new.make_and_begin")}
          </button>
          <button
            type="button"
            disabled={!ready || problem !== null || busy}
            aria-describedby={ready && problem ? `${group}-problem` : undefined}
            onClick={() => void make(false)}
          >
            {t("new.make_only")}
          </button>
          {ready && problem ? (
            <span className="hint" id={`${group}-problem`}>
              {t(problem)}
            </span>
          ) : null}
        </div>
      </footer>
    </section>
  );
}
