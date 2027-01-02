import { readFileSync } from "node:fs";
import { join } from "node:path";

import { describe, expect, it } from "vitest";

/** The colours of one side, light or dark, as the stylesheet names them. */
function tokens(css: string, dark: boolean): Record<string, string> {
  const light = /:root \{([^}]*)\}/.exec(css)![1]!;
  const night = /prefers-color-scheme: dark\) \{\s*:root \{([^}]*)\}/.exec(css)![1]!;
  const read = (block: string) => Object.fromEntries([...block.matchAll(/--([a-z-]+): (#[0-9a-f]{6});/g)].map((m) => [m[1]!, m[2]!]));
  return dark ? { ...read(light), ...read(night) } : read(light);
}

function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((at) => {
    const part = parseInt(hex.slice(at, at + 2), 16) / 255;
    return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
  }) as [number, number, number];
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** How far apart two colours are, as WCAG counts it: from 1 to 21. */
function contrast(a: string, b: string): number {
  const [light, dark] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number];
  return (light + 0.05) / (dark + 0.05);
}

const css = readFileSync(join(__dirname, "styles.css"), "utf-8");

describe.each([
  ["light", false],
  ["dark", true],
])("the %s side", (_name, dark) => {
  const c = tokens(css, dark);

  it("has text that can be read on every ground it stands on", () => {
    const grounds = ["ground", "raised", "sunk"];
    for (const ground of grounds) {
      for (const text of ["text", "dim", "accent", "good", "warn", "bad"]) {
        expect(contrast(c[text]!, c[ground]!), `${text} on ${ground}`).toBeGreaterThanOrEqual(4.5);
      }
    }
    // A state's own colour on its own ground, and the plain text there.
    for (const state of ["good", "warn", "bad"]) {
      expect(contrast(c[state]!, c[`${state}-ground`]!), `${state} on its ground`).toBeGreaterThanOrEqual(4.5);
      expect(contrast(c.text!, c[`${state}-ground`]!), `text on ${state} ground`).toBeGreaterThanOrEqual(4.5);
      expect(contrast(c.dim!, c[`${state}-ground`]!), `dim on ${state} ground`).toBeGreaterThanOrEqual(4.5);
    }
    expect(contrast(c["on-accent"]!, c.accent!), "the main button's words").toBeGreaterThanOrEqual(4.5);
  });

  it("has edges and marks that can be seen", () => {
    for (const ground of ["ground", "raised", "sunk"]) {
      for (const mark of ["edge", "focus", "accent", "bad"]) {
        expect(contrast(c[mark]!, c[ground]!), `${mark} on ${ground}`).toBeGreaterThanOrEqual(3);
      }
    }
  });
});

describe("what can be pressed", () => {
  it("is as tall as a finger needs", () => {
    // 2.5rem is 40px: over the 24px WCAG 2.2 asks of a target, with room.
    expect(/--press: 2\.5rem;/.test(css)).toBe(true);
    const smallest = [...css.matchAll(/min-height: ([0-9.]+)rem;/g)].map((m) => Number(m[1]) * 16);
    expect(Math.min(...smallest)).toBeGreaterThanOrEqual(24);
    // What opens and closes a part of the page has no height set: it is its line and this padding.
    expect(/details > summary \{\s*padding: 0\.4rem 0;/.test(css)).toBe(true);
  });

  it("fades nothing that is read", () => {
    // The pairs above are measured as written: a part made fainter would be less than they say.
    // Only what cannot be pressed is fainter, which is how a system shows that it cannot be.
    const faded = [...css.matchAll(/([^{}]+)\{[^{}]*opacity: (0?\.[0-9]+);/g)].map((m) => m[1]!.trim());
    expect(faded.filter((rule) => !/:disabled/.test(rule))).toEqual([]);
  });

  it("asks the network for nothing", () => {
    expect(/url\(|@import|@font-face/.test(css)).toBe(false);
  });
});
