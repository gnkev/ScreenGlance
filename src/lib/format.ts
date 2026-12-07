/** 0 → "0m", 45 → "<1m", 4500 → "1h 15m", 7200 → "2h". */
export function formatDuration(sec: number): string {
  if (sec <= 0) return "0m";
  if (sec < 60) return "<1m";
  const minutes = Math.floor(sec / 60);
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  if (h === 0) return `${m}m`;
  return m === 0 ? `${h}h` : `${h}h ${m}m`;
}

// `undefined` locale = the user's Windows locale, so 12/24-hour clocks follow it.
const clock = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
const hour = new Intl.DateTimeFormat(undefined, { hour: "numeric" });

/** Unix seconds → local "2:05 PM" / "14:05". */
export const formatClock = (ts: number) => clock.format(new Date(ts * 1000));

/** Unix seconds → local "2 PM" / "14". */
export const formatHour = (ts: number) => hour.format(new Date(ts * 1000));
