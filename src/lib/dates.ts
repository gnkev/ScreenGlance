/**
 * Calendar math on "YYYY-MM-DD" day strings. Days are handled as UTC dates so
 * daylight-saving changes can't shift them; the backend maps each day to real
 * timestamps using the day reset time.
 */

export type RangeKind = "day" | "week" | "month" | "year";

export interface DayRange {
  from: string;
  to: string;
}

function toDate(day: string): Date {
  const [y, m, d] = day.split("-").map(Number);
  return new Date(Date.UTC(y, m - 1, d));
}

function toDay(date: Date): string {
  return date.toISOString().slice(0, 10);
}

export function addDays(day: string, n: number): string {
  const date = toDate(day);
  date.setUTCDate(date.getUTCDate() + n);
  return toDay(date);
}

/** First day of the week for the user's locale: 0 = Sunday … 6 = Saturday. */
function firstDayOfWeek(): number {
  try {
    const locale = new Intl.Locale(navigator.language) as Intl.Locale & {
      getWeekInfo?: () => { firstDay: number };
      weekInfo?: { firstDay: number };
    };
    const info = locale.getWeekInfo?.() ?? locale.weekInfo;
    if (info) return info.firstDay % 7; // Intl uses 1 = Monday … 7 = Sunday
  } catch {
    // Fall through to Monday.
  }
  return 1;
}

/** The day/week/month/year containing `anchor`. */
export function rangeFor(kind: RangeKind, anchor: string): DayRange {
  const date = toDate(anchor);
  const y = date.getUTCFullYear();
  const m = date.getUTCMonth();
  switch (kind) {
    case "day":
      return { from: anchor, to: anchor };
    case "week": {
      const offset = (date.getUTCDay() - firstDayOfWeek() + 7) % 7;
      const from = addDays(anchor, -offset);
      return { from, to: addDays(from, 6) };
    }
    case "month":
      return {
        from: toDay(new Date(Date.UTC(y, m, 1))),
        to: toDay(new Date(Date.UTC(y, m + 1, 0))),
      };
    case "year":
      return { from: `${y}-01-01`, to: `${y}-12-31` };
  }
}

/** Moves `anchor` one range back (-1) or forward (+1). */
export function shiftAnchor(kind: RangeKind, anchor: string, direction: -1 | 1): string {
  const date = toDate(anchor);
  const y = date.getUTCFullYear();
  const m = date.getUTCMonth();
  switch (kind) {
    case "day":
      return addDays(anchor, direction);
    case "week":
      return addDays(anchor, 7 * direction);
    case "month":
      return toDay(new Date(Date.UTC(y, m + direction, 1)));
    case "year":
      return toDay(new Date(Date.UTC(y + direction, 0, 1)));
  }
}

function format(day: string, options: Intl.DateTimeFormatOptions): string {
  return new Intl.DateTimeFormat(undefined, { timeZone: "UTC", ...options }).format(toDate(day));
}

/** "Monday, December 7" · "Dec 7 – 13, 2026" · "December 2026" · "2026". */
export function rangeTitle(kind: RangeKind, { from, to }: DayRange): string {
  switch (kind) {
    case "day":
      return format(from, { weekday: "long", month: "long", day: "numeric" });
    case "week":
      return new Intl.DateTimeFormat(undefined, {
        timeZone: "UTC",
        month: "short",
        day: "numeric",
        year: "numeric",
      }).formatRange(toDate(from), toDate(to));
    case "month":
      return format(from, { month: "long", year: "numeric" });
    case "year":
      return from.slice(0, 4);
  }
}

/** Row label in week/month views: "Mon 7". */
export function dayLabel(day: string): string {
  return format(day, { weekday: "short", day: "numeric" });
}

/** "2026-03" → "Mar" (short) or "March 2026" (long). */
export function monthLabel(month: string, style: "short" | "long"): string {
  const day = `${month}-01`;
  return style === "short"
    ? format(day, { month: "short" })
    : format(day, { month: "long", year: "numeric" });
}
