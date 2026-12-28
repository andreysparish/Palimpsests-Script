import { useEffect, useId, useState } from "react";

import type { Backend, Kind, Profile, Tools, Wanted } from "../backend/types";
import { t, useLocale, verbatim } from "../i18n";
import { Icon } from "./Icon";
import { Problem, whyOf, type Why } from "./Problem";

interface Props {
  backend: Backend;
  tools: Tools;
  profiles: Profile[];
  /** A run was made: go to it, and begin it if asked to. */
  onMade: (directory: string, profile: string, begin: boolean) => void;
}

type Chosen = Record<Kind, string | null>;
const NONE: Chosen = { model: null, vision: null, mmproj: null, speech: null };

/** A profile's name and what it is for, in the chosen language if the catalogs know the profile. */
export function profileWords(profile: Profile): { title: string; about: string; translated: boolean } {
  const title = t(`profile.${profile.name}.title`);
  const about = t(`profile.${profile.name}.about`);
  const known = title !== `profile.${profile.name}.title` && about !== `profile.${profile.name}.about`;
  // A profile the catalogs do not know is shown in its own words.
  return known ? { title, about, translated: true } : { title: verbatim(profile.name), about: verbatim(profile.about), translated: false };
}

/** Which files a profile's actors can be given, in the order they are asked for. */
export function kindsOf(profile: Profile): Kind[] {
  const kinds: Kind[] = [];
  if (profile.models.vision) kinds.push("vision", "mmproj");
  if (profile.models.speech) kinds.push("speech");
  if (profile.models.language) kinds.push("model");
  return kinds;
}

/** What is asked of `pscript init`, or which sentence says why it cannot be yet. */
export function wantedOf(profile: Profile | null, directory: string, chosen: Chosen): Wanted | { problem: string } {
  if (!profile) return { problem: "new.problem.profile" };
  if (directory.trim() === "") return { problem: "new.problem.place" };
  const kinds = kindsOf(profile);
  const of = (kind: Kind) => (kinds.includes(kind) ? chosen[kind] : null);
  if ((of("vision") === null) !== (of("mmproj") === null)) return { problem: "new.problem.vision_pair" };
  return {
    directory: directory.trim(),
    profile: profile.name,
    model: of("model"),
    vision_model: of("vision"),
    mmproj: of("mmproj"),
    speech_model: of("speech"),
    n_ctx: null,
  };
}

export function NewRun({ backend, tools, profiles, onMade }: Props) {
  useLocale();
  const [name, setName] = useState<string | null>(null);
  const [directory, setDirectory] = useState("");
  // Whether the place is still the one suggested: then it follows the profile chosen.
  const [suggested, setSuggested] = useState(true);
  const [chosen, setChosen] = useState<Chosen>(NONE);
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

  const choose = async (kind: Kind) => {
    const file = await backend.chooseFile(kind).catch(() => null);
    if (file !== null) setChosen((now) => ({ ...now, [kind]: file }));
  };

  const place = async () => {
    const picked = await backend.chooseDirectory().catch(() => null);
    if (picked !== null) {
      setDirectory(picked);
      setSuggested(false);
    }
  };

  const wanted = wantedOf(profile, directory, chosen);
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
                      setName(one.name);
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
            <ul className="rows">
              {kindsOf(profile).map((kind) => (
                <li key={kind} className="row">
                  <div className="row-text">
                    <span className="row-label">{t(`new.model.${kind}`)}</span>
                    <span className={chosen[kind] ? "row-value path" : "row-value"}>{chosen[kind] ? verbatim(chosen[kind]) : t("new.model.toy")}</span>
                  </div>
                  <div className="row-actions">
                    <button type="button" onClick={() => void choose(kind)}>
                      {t("new.model.choose")}
                      <span className="sr-only"> — {t(`new.model.${kind}`)}</span>
                    </button>
                    {chosen[kind] ? (
                      <button type="button" className="ghost" onClick={() => setChosen((now) => ({ ...now, [kind]: null }))}>
                        {t("new.model.clear")}
                        <span className="sr-only"> — {t(`new.model.${kind}`)}</span>
                      </button>
                    ) : null}
                  </div>
                </li>
              ))}
            </ul>
          ) : (
            <p className="hint">{t("new.models.first")}</p>
          )}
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
