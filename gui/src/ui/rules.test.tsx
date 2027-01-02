import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, describe, expect, it } from "vitest";
import type { Rules } from "../backend/types";
import { missing, setLocale } from "../i18n";
import { RulesShown } from "./Rules";

const NONE: Rules = {
  digest: "bb1887fe50237936ba56c4d27af1f2d772eb226baaf3ea901c550c2312bf9cac",
  more: 0,
  names_more: 0,
  messages: [],
  boards: [],
  files_in: [],
  files_out: [],
  tools: [],
  searches: [],
  queries: [],
  things: [],
  signals: [],
  stop_requests: [],
  stops: [],
};

/** One rule of every kind, with every part that is said of it. */
const ALL: Rules = {
  ...NONE,
  messages: [{ from: ["reader"], to: ["checker"], schema: "summary/1", hold: true, not_with: ["secret:*"], vouch: ["untrusted:@in"] }],
  boards: [
    { area: "notes", mode: "log", writers: ["reader"], readers: ["checker"] },
    { area: "said-before", mode: "latest", writers: ["reader"], readers: ["reader"] },
  ],
  files_in: [
    { to: "reader", schema: "document/1", types: ["application/pdf"], max_bytes: 50_000_000, by: "pdf", makes: "text/markdown", max_made_bytes: 8000, labels: ["seen"] },
    { to: "eye", schema: "picture/1", types: ["image/png"], max_bytes: 1_000_000, by: null, makes: null, max_made_bytes: null, labels: [] },
  ],
  files_out: [{ actors: ["reader"], types: ["text/markdown"], max_bytes: 100_000, hold: true, not_with: [], vouch: [] }],
  tools: [{ actors: ["reader"], tool: "clock", returns_untrusted: true }],
  searches: [{ actors: ["reader"], collection: "laws", max_passages: 3, returns_untrusted: true, labels: ["read:laws"] }],
  queries: [
    { actors: ["reader"], source: "claims", query: "by_policy", sql: "select no from claims where policy = %(policy)s", params: ["policy: text"], max_rows: 7, returns_untrusted: true, labels: ["client"], not_with: ["untrusted:@in"] },
    { actors: ["checker"], source: "claims", query: null, sql: null, params: [], max_rows: 9, returns_untrusted: false, labels: [], not_with: [] },
  ],
  things: [{ actors: ["eye"], types: ["image/*"], max_bytes: 2_000_000 }],
  signals: [{ from: ["checker"], signal: "alarm" }],
  stop_requests: [{ from: ["checker"], targets: ["reader"], levels: ["pause", "emergency", "unheard-of"] }],
  stops: [
    { target: "@all", level: "pause", budget: "messages", over: 21, window_ms: 60_000, signal: null },
    { target: "reader", level: "stop", budget: "unheard_of", over: 5, window_ms: 1500, signal: null },
    { target: "reader", level: "switch", budget: null, over: 0, window_ms: 0, signal: "alarm" },
  ],
};

const text = (told: Rules) => renderToStaticMarkup(<RulesShown told={told} />).replace(/<[^>]+>/g, "");

afterEach(() => setLocale(null));

describe("what a session may do, in words", () => {
  for (const locale of ["en", "uk"]) {
    it(`says every kind of rule and every part of it (${locale})`, () => {
      setLocale(locale);
      const before = missing().length;
      const said = text(ALL);
      // No word is wanting, and nothing of a rule is left as a blank or as its name in the program.
      expect(missing().length).toBe(before);
      expect(said).not.toMatch(/\{[a-z_]+\}|rules\.|undefined|null|NaN/);
      for (const named of ["reader", "checker", "summary/1", "secret:*", "untrusted:@in", "notes", "said-before", "application/pdf", "text/markdown", "seen", "image/png", "clock", "laws", "read:laws", "claims", "by_policy", "select no from claims where policy = %(policy)s", "policy: text", "client", "image/*", "alarm", "unheard-of", "unheard_of", "bb1887fe50237936"])
        expect(said).toContain(named);
      // A count it knows is said in words, not by its name; every actor is said to be counted each by itself.
      expect(said).not.toContain("messages:");
      expect(said).not.toContain("@all");
      expect(said).toContain("21");
      expect(said).toContain(locale === "uk" ? "1,5" : "1.5");
      // How much may be made of a file is said beside how large the file may be.
      expect(said).toMatch(/8[\s\u00a0.,]?000|8 (kB|кБ)/);
    });

    it(`says that a policy lets nothing, or that not all of it is shown (${locale})`, () => {
      setLocale(locale);
      const nothing = renderToStaticMarkup(<RulesShown told={NONE} />);
      expect(nothing).not.toContain("<h3>");
      expect(nothing).toContain(locale === "uk" ? "нічого не дозволяє" : "lets nothing");
      // Of a session that is not made yet, they are said as what it will carry.
      const made = renderToStaticMarkup(<RulesShown told={ALL} />);
      const unmade = renderToStaticMarkup(<RulesShown told={ALL} before />);
      expect(unmade).not.toBe(made);
      expect(unmade.replace(/<p class="hint">[^<]*<\/p>/, "")).toContain("<h3>");
      const whole = renderToStaticMarkup(<RulesShown told={ALL} />);
      expect(whole).not.toContain("notice warn");
      for (const cut of [{ more: 3 }, { names_more: 1 }]) {
        const some = renderToStaticMarkup(<RulesShown told={{ ...ALL, ...cut }} />);
        // Said at the top, in the place of the words that what is not let is not let through.
        expect(some).toContain("notice warn");
        expect(some.indexOf("notice warn")).toBeLessThan(some.indexOf("<h3>"));
        expect(some).not.toContain(locale === "uk" ? "того воно не пропустить" : "it does not let through");
      }
    });
  }
});
