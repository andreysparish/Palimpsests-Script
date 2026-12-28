import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

import { describe, expect, it } from "vitest";

import { CATALOGS, LOCALES, missing, negotiate, setLocale, t, tn } from "./index";

const SOURCES = join(__dirname, "..");

/** Every file of the page that is not a test. */
function sources(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) return sources(path);
    return /\.(ts|tsx)$/.test(entry.name) && !/\.test\./.test(entry.name) ? [path] : [];
  });
}

/**
 * The keys the page asks the catalogs for: those it gives to `t`, `tn` or `tr` as they are
 * written; every other piece of text in it that has the shape of a key; and the beginnings
 * of keys it makes from a part that varies.
 */
function asked(): { given: Set<string>; written: Set<string>; begun: Set<string> } {
  const given = new Set<string>();
  const written = new Set<string>();
  const begun = new Set<string>();
  for (const file of sources(SOURCES)) {
    const text = readFileSync(file, "utf-8");
    for (const match of text.matchAll(/\bt[nr]?\(\s*"([a-z_0-9.]+)"/g)) given.add(match[1]!);
    for (const match of text.matchAll(/"([a-z_]+(?:\.[a-z_0-9]+)+)"/g)) written.add(match[1]!);
    for (const match of text.matchAll(/`([a-z_]+(?:\.[a-z_]+)*\.)\$\{/g)) begun.add(match[1]!);
  }
  return { given, written, begun };
}

describe("the catalogs", () => {
  const english = CATALOGS.en!;

  it("are English first, and Ukrainian", () => {
    expect(LOCALES).toEqual(["en", "uk"]);
    expect(negotiate(["uk-UA", "en"])).toBe("uk");
    expect(negotiate(["de-DE"])).toBe("en");
  });

  it("have the same sentences, with the same things to fill in", () => {
    const blanks = (text: string) => [...text.matchAll(/\{(\w+)\}/g)].map((match) => match[1]!).sort();
    for (const [tag, catalog] of Object.entries(CATALOGS)) {
      expect(Object.keys(catalog).sort(), tag).toEqual(Object.keys(english).sort());
      for (const [key, entry] of Object.entries(catalog)) {
        const source = english[key]!;
        const forms = typeof entry === "string" ? [entry] : Object.values(entry);
        const wanted = blanks(typeof source === "string" ? source : source.other!);
        for (const form of forms) expect(blanks(form), `${tag} ${key}`).toEqual(wanted);
        expect(forms.every((form) => form.trim() !== ""), `${tag} ${key}`).toBe(true);
      }
    }
  });

  it("have a plural for every count a language tells apart", () => {
    for (const [tag, catalog] of Object.entries(CATALOGS)) {
      const categories = new Intl.PluralRules(tag).resolvedOptions().pluralCategories;
      for (const [key, entry] of Object.entries(catalog)) {
        if (typeof entry === "string") continue;
        expect(Object.keys(entry).sort(), `${tag} ${key}`).toEqual([...categories].sort());
      }
    }
  });

  it("have every sentence the page asks for, and none it does not", () => {
    const { given, written, begun } = asked();
    const keys = Object.keys(english);
    for (const key of given) expect(keys, key).toContain(key);
    // What the run's state names as a sentence's key is asked for too.
    for (const key of written) if (/^(event|said)\./.test(key)) expect(keys, key).toContain(key);
    for (const start of begun) expect(keys.some((key) => key.startsWith(start)), start).toBe(true);
    const used = (key: string) =>
      given.has(key) || written.has(key) || [...begun].some((start) => key.startsWith(start)) || key.startsWith("meta.");
    expect(keys.filter((key) => !used(key))).toEqual([]);
  });

  it("fill a sentence, and choose a plural by the language", () => {
    setLocale("en");
    expect(t("event.message", { from: "ear", to: "writer", schema: "heard/1" })).toBe("ear sent a message to writer (heard/1).");
    expect(tn("run.timeline.hidden", 1)).toBe("1 more");
    setLocale("uk");
    expect(t("run.status.running")).toBe("Працює");
    expect(tn("run.notice.waiting", 1).startsWith("1 річ чекає")).toBe(true);
    expect(tn("run.notice.waiting", 3).startsWith("3 речі чекають")).toBe(true);
    expect(tn("run.notice.waiting", 5).startsWith("5 речей чекають")).toBe(true);
    setLocale("en");
    expect(missing()).toEqual([]);
    // A key no catalog has is shown as itself, and counted.
    expect(t("no.such.key")).toBe("no.such.key");
    expect(missing()).toEqual(["no.such.key"]);
  });
});
