// Local calendar dates as YYYY-MM-DD strings, the way due dates are stored.
// Weeks start on Monday, as in the rest of the app.
import { isoDate } from "./format";

/** The local midnight of a YYYY-MM-DD date. */
export function parseIso(date: string): Date {
  const [y, m, d] = date.split("-").map(Number);
  return new Date(y, m - 1, d);
}

export function addDays(date: string, days: number): string {
  const d = parseIso(date);
  d.setDate(d.getDate() + days);
  return isoDate(d);
}

/** The Monday of the week holding `date`. */
export function mondayOf(date: string): string {
  const d = parseIso(date);
  return addDays(date, -((d.getDay() + 6) % 7));
}

/** The first day of the month holding `date`. */
export function monthStart(date: string): string {
  const d = parseIso(date);
  return isoDate(new Date(d.getFullYear(), d.getMonth(), 1));
}

/** `date` moved by whole months, on the 1st. */
export function addMonths(date: string, months: number): string {
  const d = parseIso(date);
  return isoDate(new Date(d.getFullYear(), d.getMonth() + months, 1));
}

/** The days a month view shows: whole weeks, Monday to Sunday, that cover the month. */
export function monthDays(date: string): string[] {
  const first = monthStart(date);
  const last = addDays(addMonths(first, 1), -1);
  const start = mondayOf(first);
  const end = addDays(mondayOf(last), 6);
  const out: string[] = [];
  for (let d = start; d <= end; d = addDays(d, 1)) out.push(d);
  return out;
}

/** Monday to Sunday of the week holding `date`. */
export function weekDays(date: string): string[] {
  const start = mondayOf(date);
  return Array.from({ length: 7 }, (_, i) => addDays(start, i));
}

/** The local date a Unix time in ms falls on. */
export function dateOfMs(ms: number): string {
  return isoDate(new Date(ms));
}

/** Short weekday names, Monday first, in the person's language. */
export function weekdayNames(style: "short" | "narrow" = "short"): string[] {
  return weekDays("2026-12-21").map((d) => parseIso(d).toLocaleDateString(undefined, { weekday: style }));
}

/** "December 2026". */
export function monthTitle(date: string): string {
  return parseIso(date).toLocaleDateString(undefined, { month: "long", year: "numeric" });
}

/** "Tue 22 Dec". */
export function dayTitle(date: string): string {
  return parseIso(date).toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "short" });
}

/** "Tuesday 22 December 2026", for screen readers and tooltips. */
export function dayLong(date: string): string {
  return parseIso(date).toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long", year: "numeric" });
}

/** "21 – 27 Dec 2026", or across months "28 Dec 2026 – 3 Jan 2027". */
export function weekTitle(date: string): string {
  const [a, b] = [parseIso(mondayOf(date)), parseIso(addDays(mondayOf(date), 6))];
  const sameMonth = a.getMonth() === b.getMonth() && a.getFullYear() === b.getFullYear();
  const end = b.toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
  const start = sameMonth
    ? String(a.getDate())
    : a.toLocaleDateString(undefined, { day: "numeric", month: "short", ...(a.getFullYear() !== b.getFullYear() ? { year: "numeric" } : {}) });
  return `${start} – ${end}`;
}
