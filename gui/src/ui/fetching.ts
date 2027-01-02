import { useCallback, useEffect, useRef, useState } from "react";

import type { Backend, FetchState, Model } from "../backend/types";
import { whyOf, type Why } from "./Problem";

/** How a fetch that has ended came out. */
export type Outcome =
  | { is: "fetched"; name: string; bytes: number; sha256: string; pinned: boolean; notAdded: string | null }
  | { is: "refused"; why: string }
  | { is: "stopped" }
  | { is: "failed"; why: string };

/** A fetch as the page follows it: kept by the window and not by one of its pages, so that it goes on being followed when another page is looked at. */
export interface Fetching {
  /** What may be fetched, as the shell last said it; null until it has. */
  state: FetchState | null;
  /** Why the shell could not say. */
  problem: Why | null;
  going: boolean;
  /** Asked to stop, and not ended yet. */
  stopping: boolean;
  bytes: number;
  of: number | null;
  outcome: Outcome | null;
  /** Ask the shell again what may be fetched. */
  look(): void;
  fetch(url: string, sha256: string): Promise<void>;
  stop(): void;
}

export function useFetching(backend: Backend, onModels: (models: Model[]) => void): Fetching {
  const [state, setState] = useState<FetchState | null>(null);
  const [problem, setProblem] = useState<Why | null>(null);
  const [going, setGoing] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [coming, setComing] = useState<{ bytes: number; of: number | null }>({ bytes: 0, of: null });
  const [outcome, setOutcome] = useState<Outcome | null>(null);
  // What the fetch said before it ended: its ending is told last, and says less.
  const said = useRef<Outcome | null>(null);
  const looking = useRef(0);
  // How many times a fetch was begun or ended: what the shell said of one before is not said of the next.
  const turn = useRef(0);

  // Whatever a fetch tells is heard for as long as the window is there, whichever page is shown
  // and whoever began it.
  useEffect(
    () =>
      backend.onFetch(({ told, models, not_added }) => {
        if (told.is === "coming") setComing({ bytes: told.bytes, of: told.of });
        else if (told.is === "fetched") {
          said.current = { is: "fetched", name: told.name, bytes: told.bytes, sha256: told.sha256, pinned: told.pinned, notAdded: not_added };
          if (models) onModels(models);
        } else if (told.is === "refused") said.current = { is: "refused", why: told.why };
        else {
          turn.current += 1;
          setGoing(false);
          setStopping(false);
          setOutcome(said.current ?? (told.stopped ? { is: "stopped" } : { is: "failed", why: told.why ?? "" }));
          said.current = null;
        }
      }),
    [backend, onModels],
  );

  const look = useCallback(() => {
    const mine = ++looking.current;
    const at = turn.current;
    backend
      .fetchState()
      .then((found) => {
        if (mine !== looking.current) return;
        setState(found);
        setProblem(null);
        // Whether one is going is the shell's to say, unless one was begun or ended here meanwhile.
        if (at === turn.current) setGoing(found.going);
      })
      .catch((error: unknown) => {
        if (mine !== looking.current) return;
        setState(null);
        setProblem(whyOf(error));
      });
  }, [backend]);

  const fetch = useCallback(
    async (url: string, sha256: string) => {
      turn.current += 1;
      setOutcome(null);
      setComing({ bytes: 0, of: null });
      said.current = null;
      setStopping(false);
      setGoing(true);
      try {
        await backend.fetchModel(url, sha256);
      } catch (error) {
        // Nothing was begun: there is no ending to be told of.
        turn.current += 1;
        setGoing(false);
        setOutcome({ is: "failed", why: whyOf(error).why });
      }
    },
    [backend],
  );

  const stop = useCallback(() => {
    setStopping(true);
    backend.stopFetch().catch(() => setStopping(false));
  }, [backend]);

  return { state, problem, going, stopping, bytes: coming.bytes, of: coming.of, outcome, look, fetch, stop };
}
