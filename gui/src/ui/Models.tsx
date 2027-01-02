import { useState } from "react";

import type { Backend, Model } from "../backend/types";
import { t, tn, useLocale, verbatim } from "../i18n";
import { Fetch } from "./Fetch";
import { Icon } from "./Icon";
import { Problem, Said, whyOf, type Why } from "./Problem";
import type { Fetching } from "./fetching";
import { bytes } from "./format";

interface Props {
  backend: Backend;
  models: Model[];
  onModels: (models: Model[]) => void;
  fetching: Fetching;
}

/** Ask the person for model files and add them; why any was not added. */
export async function addModels(backend: Backend, onModels: (models: Model[]) => void): Promise<string[]> {
  const added = await backend.addModels();
  onModels(added.models);
  return added.refused;
}

/** The models there are on this computer, as the window knows them: added from files, taken out again. */
export function Models({ backend, models, onModels, fetching }: Props) {
  useLocale();
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<Why | null>(null);
  const [refused, setRefused] = useState<string[]>([]);

  const act = async (what: () => Promise<string[]>) => {
    setBusy(true);
    setProblem(null);
    setRefused([]);
    try {
      setRefused(await what());
    } catch (error) {
      setProblem(whyOf(error));
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="page models" aria-labelledby="models-title">
      <header className="page-head">
        <h1 id="models-title">{t("models.title")}</h1>
        <p className="lede">{t("models.lede")}</p>
      </header>

      <div className="actions">
        <button type="button" className="primary" disabled={busy} onClick={() => void act(() => addModels(backend, onModels))}>
          <Icon name="plus" />
          {t("models.add")}
        </button>
        <span className="hint">{t("models.add.hint")}</span>
      </div>
      {problem ? <Problem problem={problem} /> : null}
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

      <h2 id="models-list">{tn("models.count", models.length)}</h2>
      {models.length === 0 ? (
        <p className="empty">{t("models.none")}</p>
      ) : (
        <ul className="rows" aria-labelledby="models-list">
          {models.map((model) => (
            <li key={model.path} className="row">
              <div className="row-text">
                <span className="row-label">
                  <span lang="en">{verbatim(model.name)}</span> <span className="chip">{t(`models.kind.${model.kind}`)}</span>
                </span>
                <span className="row-value">
                  {bytes(model.bytes)}
                  {model.architecture ? (
                    <>
                      {" · "}
                      <span lang="en">{verbatim(model.architecture)}</span>
                    </>
                  ) : null}
                  {model.context !== null ? ` · ${tn("models.context", model.context)}` : ""}
                </span>
                <span className="row-value path">{verbatim(model.path)}</span>
                {model.reckoned ? (
                  <span className="row-value digest">
                    SHA-256 <span lang="en" className="sha">{verbatim(model.reckoned.sha256)}</span>
                  </span>
                ) : (
                  <span className="row-value">{t("models.sha.unknown")}</span>
                )}
              </div>
              <div className="row-actions">
                <button
                  type="button"
                  className="ghost"
                  disabled={busy}
                  onClick={() =>
                    void act(async () => {
                      onModels(await backend.forgetModel(model.path));
                      return [];
                    })
                  }
                >
                  {t("models.forget")}
                  <span className="sr-only"> — {verbatim(model.name)}</span>
                </button>
              </div>
            </li>
          ))}
        </ul>
      )}
      {models.some((model) => model.kind === "embedder") ? <p className="hint">{t("models.embedder.note")}</p> : null}
      {models.length > 0 ? <p className="hint">{t("models.sha.about")}</p> : null}
      <p className="hint">{t("models.kept")}</p>
      <Fetch fetching={fetching} />
    </section>
  );
}
