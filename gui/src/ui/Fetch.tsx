import { useEffect, useRef, useState } from "react";

import { t, tr, useLocale, verbatim } from "../i18n";
import { Icon } from "./Icon";
import { Problem, Said } from "./Problem";
import { bytes } from "./format";
import type { Fetching } from "./fetching";

/** How far a fetch has come, in a hundred: null when the host did not say how much there is. */
export function percent(have: number, of: number | null): number | null {
  if (of === null || of <= 0) return null;
  return Math.max(0, Math.min(100, Math.floor((have / of) * 100)));
}

/**
 * A model's file brought from the network: offered only where a fetch policy on this computer
 * allows it. The page gives an address and the file's SHA-256; a program apart fetches, and
 * holds both against the policy.
 */
export function Fetch({ fetching }: { fetching: Fetching }) {
  useLocale();
  const [url, setUrl] = useState("");
  const [sha, setSha] = useState("");
  const title = useRef<HTMLHeadingElement>(null);
  const stopButton = useRef<HTMLButtonElement>(null);
  const { state, problem, going, stopping, outcome } = fetching;
  const policy = state?.policy ?? null;
  const allowed = policy !== null && policy.allow;

  // The keyboard goes with the button that was pressed: to "Stop" when "Fetch" becomes it, and
  // to the section's title when that is gone, where what became of the fetch is said. It is
  // taken from nowhere else.
  const was = useRef(going);
  const fromGo = useRef(false);
  useEffect(() => {
    if (going && !was.current && fromGo.current) stopButton.current?.focus();
    if (!going && was.current) {
      const at = document.activeElement;
      if (at === null || at === document.body || at === stopButton.current) title.current?.focus();
    }
    if (!going) fromGo.current = false;
    was.current = going;
  }, [going]);

  if (!state && !problem) return null;
  const done = percent(fetching.bytes, fetching.of);
  const ready = url.trim() !== "" && (!policy?.pinned || sha.trim() !== "");
  return (
    <section className="fetch" aria-labelledby="fetch-title">
      <h2 id="fetch-title" ref={title} tabIndex={-1}>
        {t("fetch.title")}
      </h2>
      {problem ? <Problem problem={problem} /> : null}
      {state && !allowed ? (
        <>
          <p className="hint">{t("fetch.off")}</p>
          <p className="hint">{tr("fetch.off.where", { file: <span className="path">{verbatim(state.file)}</span> })}</p>
        </>
      ) : null}
      {state && policy && allowed ? (
        <>
          <p className="hint">
            {tr("fetch.allowed", {
              hosts: (
                <span lang="en">
                  {policy.hosts.map((host, at) => (
                    <span key={host}>
                      {at > 0 ? ", " : null}
                      {verbatim(host)}
                    </span>
                  ))}
                </span>
              ),
              most: bytes(policy.at_most_bytes),
            })}
          </p>
          <form
            className="fetch-form"
            onSubmit={(sent) => {
              sent.preventDefault();
              if (going || !ready) return;
              fromGo.current = document.activeElement instanceof HTMLButtonElement;
              void fetching.fetch(url, sha);
            }}
          >
            <label htmlFor="fetch-url">{t("fetch.url")}</label>
            <input
              id="fetch-url"
              type="text"
              inputMode="url"
              autoComplete="off"
              autoCapitalize="off"
              spellCheck={false}
              maxLength={4096}
              placeholder="https://"
              value={url}
              readOnly={going}
              onChange={(typed) => setUrl(typed.target.value)}
            />
            <label htmlFor="fetch-sha">{policy.pinned ? t("fetch.sha.needed") : t("fetch.sha.optional")}</label>
            <input
              id="fetch-sha"
              type="text"
              autoComplete="off"
              autoCapitalize="off"
              spellCheck={false}
              maxLength={80}
              aria-describedby="fetch-sha-hint"
              value={sha}
              readOnly={going}
              onChange={(typed) => setSha(typed.target.value)}
            />
            <p className="hint" id="fetch-sha-hint">
              {policy.pinned ? t("fetch.sha.hint.needed") : t("fetch.sha.hint.optional")}
            </p>
            {going ? null : (
              <div className="actions">
                <button type="submit" className="primary" disabled={!ready}>
                  <Icon name="plus" />
                  {t("fetch.go")}
                </button>
                <span className="hint">{t("fetch.go.hint")}</span>
              </div>
            )}
          </form>
        </>
      ) : null}
      {/* What is going on is shown, and can be stopped, whatever has become of the policy since. */}
      {going ? (
        <div className="fetch-coming">
          <progress id="fetch-progress" aria-label={t("fetch.coming.label")} max={100} value={done ?? undefined} />
          <span>
            {fetching.of !== null
              ? t("fetch.coming.of", { have: bytes(fetching.bytes), of: bytes(fetching.of), percent: String(done ?? 0) })
              : t("fetch.coming", { have: bytes(fetching.bytes) })}
          </span>
          <div className="actions">
            <button
              ref={stopButton}
              id="fetch-stop"
              type="button"
              aria-disabled={stopping}
              onClick={() => {
                if (!stopping) fetching.stop();
              }}
            >
              <Icon name="stop" />
              {stopping ? t("fetch.stopping") : t("fetch.stop")}
            </button>
          </div>
        </div>
      ) : null}
      <div role="status">
        {outcome?.is === "fetched" ? (
          <div className={outcome.notAdded || !outcome.pinned ? "notice warn" : "notice good"} id="fetch-outcome">
            <Icon name={outcome.notAdded || !outcome.pinned ? "warn" : "check"} />
            <div>
              <p>
                {tr(outcome.notAdded ? "fetch.fetched.not_added" : "fetch.fetched", {
                  name: <span lang="en">{verbatim(outcome.name)}</span>,
                  size: bytes(outcome.bytes),
                })}
              </p>
              {outcome.notAdded ? (
                <p>
                  <Said words={outcome.notAdded} />
                </p>
              ) : null}
              <p className="row-value path">SHA-256 {verbatim(outcome.sha256)}</p>
              <p className="hint">{outcome.pinned ? t("fetch.fetched.pinned") : t("fetch.fetched.unpinned")}</p>
            </div>
          </div>
        ) : outcome?.is === "refused" || outcome?.is === "failed" ? (
          <div className="notice bad" id="fetch-outcome">
            <Icon name="warn" />
            <div>
              <p>{t(outcome.is === "refused" ? "fetch.refused" : "fetch.failed")}</p>
              {outcome.why ? (
                <p>
                  <Said words={outcome.why} />
                </p>
              ) : null}
              {outcome.is === "refused" ? <p className="hint">{t("fetch.nothing_kept")}</p> : null}
            </div>
          </div>
        ) : outcome?.is === "stopped" ? (
          <p className="notice" id="fetch-outcome">
            {t("fetch.stopped")}
          </p>
        ) : null}
      </div>
      {state ? <p className="hint">{tr("fetch.kept", { to: <span className="path">{verbatim(state.to)}</span> })}</p> : null}
    </section>
  );
}
