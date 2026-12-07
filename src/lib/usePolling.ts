import { useEffect, useState } from "react";

/** How often screens reload data the live ticks don't cover. */
export const REFRESH_MS = 30_000;

/**
 * Runs `load()` now, again whenever `deps` change, and every REFRESH_MS while
 * `poll` is true. `reload` runs it right away (e.g. after an edit).
 */
export function usePolling<T>(load: () => Promise<T>, deps: unknown[], poll = true) {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [nonce, setNonce] = useState(0);

  useEffect(() => {
    let cancelled = false;
    const run = () => {
      load()
        .then((result) => {
          if (cancelled) return;
          setData(result);
          setError(null);
        })
        .catch((e: unknown) => {
          if (!cancelled) setError(String(e));
        });
    };
    run();
    const timer = poll ? window.setInterval(run, REFRESH_MS) : undefined;
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
    // `deps` lists what `load` uses, like a useEffect dependency list.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [...deps, poll, nonce]);

  return { data, error, reload: () => setNonce((n) => n + 1) };
}
