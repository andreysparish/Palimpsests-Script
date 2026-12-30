/**
 * The page inside the window: everything is asked of the shell, which does
 * it with the core. The page names no file to be read, written or run: it
 * says which run, and which of the things the shell showed it.
 */

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";

import type { Added, Backend, FetchCarried, FetchState, Files, Model, Opened, Profile, Text, Told, Tools, Wanted } from "./types";

interface Carried {
  directory: string;
  told: Told;
}

export const tauri: Backend = {
  real: true,
  tools: () => invoke<Tools>("find_tools"),
  chooseProgram: (which) => invoke<Tools | null>("choose_program", { which }),
  resetTools: () => invoke<Tools>("reset_tools"),
  profiles: () => invoke<Profile[]>("profiles"),
  suggestPlace: (profile) => invoke<string>("suggest_place", { profile }),
  chooseDirectory: () => invoke<string | null>("choose_directory"),
  listModels: () => invoke<Model[]>("list_models"),
  addModels: () => invoke<Added>("add_models"),
  forgetModel: (path) => invoke<Model[]>("forget_model", { path }),
  fetchState: () => invoke<FetchState>("fetch_state"),
  fetchModel: (url, sha256) => invoke("fetch_model", { url, sha256 }),
  onFetch(tell) {
    let stop: (() => void) | null = null;
    let stopped = false;
    void listen<FetchCarried>("fetch-told", (event) => tell(event.payload)).then((unlisten) => {
      if (stopped) unlisten();
      else stop = unlisten;
    });
    return () => {
      stopped = true;
      stop?.();
    };
  },
  stopFetch: () => invoke("stop_fetching"),
  make: (wanted: Wanted) => invoke<string>("make_run", { wanted }),
  open: (directory) => invoke<Opened>("open_run", { directory }),
  async begin(directory, tell) {
    // Listening before the run is begun, so that nothing it tells is missed.
    const stop = await listen<Carried>("run-told", (event) => {
      if (event.payload.directory !== directory) return;
      tell(event.payload.told);
      if (event.payload.told.is === "ended") stop();
    });
    try {
      await invoke("begin", { directory });
    } catch (error) {
      stop();
      throw error;
    }
  },
  askToEnd: (directory) => invoke("ask_to_end", { directory }),
  setGoing: (directory) => invoke("set_going", { directory }),
  fullStop: (directory) => invoke("full_stop", { directory }),
  files: (directory) => invoke<Files>("list_files", { directory }),
  addFiles: (directory) => invoke<string[]>("add_files", { directory }),
  putDropped: (directory) => invoke<string[]>("put_dropped", { directory }),
  putNote: (directory, text) => invoke<string>("put_note", { directory, text }),
  readOut: (directory, name) => invoke<Text>("read_out", { directory, name }),
  reveal: (directory, which) => invoke("reveal", { directory, which }),
  verify: (directory) => invoke<string>("verify", { directory }),
  onDrop(dropped, over) {
    let stop: (() => void) | null = null;
    let stopped = false;
    void getCurrentWebview()
      .onDragDropEvent((event) => {
        const type = event.payload.type;
        if (type === "enter" || type === "over") over(true);
        else over(false);
        // Which files they are is the shell's to know: the page says only where they go.
        if (type === "drop" && event.payload.paths.length > 0) dropped();
      })
      .then((unlisten) => {
        if (stopped) unlisten();
        else stop = unlisten;
      });
    return () => {
      stopped = true;
      stop?.();
    };
  },
  onCloseAsked(asked) {
    let stop: (() => void) | null = null;
    let stopped = false;
    void listen("close-asked", () => asked()).then((unlisten) => {
      if (stopped) unlisten();
      else stop = unlisten;
    });
    return () => {
      stopped = true;
      stop?.();
    };
  },
  closeAnyway: () => invoke("close_anyway"),
};
