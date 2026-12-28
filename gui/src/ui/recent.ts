/**
 * The runs this window made or opened, newest first: kept in the window's
 * own storage, best effort. It is a list of places, not of what is in
 * them: a run is read from its directory each time it is opened.
 */

export interface Recent {
  directory: string;
  profile: string;
  at: number;
}

const KEY = "scriptor.recent";
export const RECENT_AT_MOST = 30;

function isRecent(value: unknown): value is Recent {
  if (typeof value !== "object" || value === null) return false;
  const one = value as Record<string, unknown>;
  return typeof one.directory === "string" && typeof one.profile === "string" && typeof one.at === "number";
}

export function readRecent(storage: Pick<Storage, "getItem"> | undefined = globalThis.localStorage): Recent[] {
  try {
    const kept: unknown = JSON.parse(storage?.getItem(KEY) ?? "[]");
    return Array.isArray(kept) ? kept.filter(isRecent).slice(0, RECENT_AT_MOST) : [];
  } catch {
    return [];
  }
}

/** The list with this run first, once. */
export function withRecent(list: Recent[], one: Recent): Recent[] {
  return [one, ...list.filter((other) => other.directory !== one.directory)].slice(0, RECENT_AT_MOST);
}

export function withoutRecent(list: Recent[], directory: string): Recent[] {
  return list.filter((one) => one.directory !== directory);
}

export function writeRecent(list: Recent[], storage: Pick<Storage, "setItem"> | undefined = globalThis.localStorage): void {
  try {
    storage?.setItem(KEY, JSON.stringify(list));
  } catch {
    /* a window without storage forgets */
  }
}

/** The last part of a path, on either kind of system: what a run is called in the list. */
export function lastPart(path: string): string {
  const parts = path.split(/[\\/]/).filter((part) => part !== "");
  return parts.at(-1) ?? path;
}
