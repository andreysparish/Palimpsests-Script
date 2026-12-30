/**
 * The catalog as the shell last told it. The shell numbers each state of
 * the catalog; what it tells comes by two ways (answers to what the page
 * asked, and news it sends unasked), and the two can arrive out of turn. So
 * the page keeps the latest by its number, and whoever asked is given that
 * one, never an earlier state than one already heard of.
 */

import type { Model } from "./types";

/** A state of the catalog, with its number: a later state has a higher one. */
export interface Catalog {
  rev: number;
  models: Model[];
}

export interface Latest {
  /** Take in a state that was told. Returns the latest there is, and whether this one was news. */
  heard(told: Catalog): { models: Model[]; news: boolean };
}

export function latest(): Latest {
  let now: Catalog | null = null;
  return {
    heard(told) {
      const news = now === null || told.rev > now.rev;
      if (news) now = told;
      return { models: now!.models, news };
    },
  };
}
