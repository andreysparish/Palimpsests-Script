import { isFailed } from "../backend/types";
import { t, verbatim } from "../i18n";
import { Icon } from "./Icon";

/** Why something could not be done: which thing it was, and what the program said of it. */
export interface Why {
  what: string | null;
  why: string;
}

export function whyOf(error: unknown): Why {
  return isFailed(error) ? { what: error.what, why: error.why } : { what: null, why: String(error) };
}

/** What was being done, in the page's language. */
export function lead(what: string | null): string {
  const key = `failed.${what ?? "other"}`;
  const said = t(key);
  return said === key ? t("failed.other") : said;
}

/** What a program said, as it said it: in English, and marked so for whoever has it read out. */
export function Said({ words }: { words: string }) {
  return (
    <span className="said" lang="en">
      {verbatim(words)}
    </span>
  );
}

/** A failure: first what was being done, in the page's language; then the program's own words. */
export function Problem({ problem }: { problem: Why }) {
  return (
    <p className="notice bad" role="alert">
      <Icon name="warn" />
      <span>
        {lead(problem.what)} <Said words={problem.why} />
      </span>
    </p>
  );
}
