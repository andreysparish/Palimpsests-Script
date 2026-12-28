/**
 * Small pictures drawn here: none is fetched. Each is beside words that
 * say the same, so none carries a meaning alone.
 */

const PATHS: Record<string, string> = {
  plus: "M12 5v14M5 12h14",
  check: "M5 12.5l4.5 4.5L19 7.5",
  dot: "M12 12h.01",
  warn: "M12 4l9 16H3zM12 10v5M12 17.5v.5",
  cross: "M6 6l12 12M18 6L6 18",
  stop: "M7 7h10v10H7z",
  end: "M5 12h10M11 7l5 5-5 5M19 5v14",
  file: "M7 3h7l4 4v14H7zM14 3v4h4",
  folder: "M3 7h6l2 2h10v10H3z",
  play: "M8 5l11 7-11 7z",
  info: "M12 11v6M12 7.5v.5M12 3a9 9 0 100 18 9 9 0 000-18z",
  shield: "M12 3l8 3v6c0 4.5-3.2 7.9-8 9-4.8-1.1-8-4.5-8-9V6z",
  in: "M12 4v11M7 11l5 5 5-5M5 20h14",
  pause: "M8 6v12M16 6v12",
};

export function Icon({ name }: { name: keyof typeof PATHS | string }) {
  return (
    <svg className="icon" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path d={PATHS[name] ?? PATHS.dot} />
    </svg>
  );
}
