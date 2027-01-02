import { mock } from "./mock";
import { tauri } from "./tauri";
import type { Backend } from "./types";

/** Whether the page is inside the window: the shell puts its own name on it. */
function inWindow(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/** The shell if there is one, else a stand-in that does nothing and says so. */
export const backend: Backend = inWindow() ? tauri : mock();
