import { z } from "zod";

function isLeapYear(year: number): boolean {
  return (year % 4 === 0 && year % 100 !== 0) || year % 400 === 0;
}

function daysInMonth(year: number, month: number): number {
  if (month === 2) {
    return isLeapYear(year) ? 29 : 28;
  }
  if (month === 4 || month === 6 || month === 9 || month === 11) {
    return 30;
  }
  return 31;
}

// Matches the Rust UtcTimestamp contract backed by jiff::Timestamp, whose UTC
// ceiling is 9999-12-30T22:00:00.999999999Z because it reserves offset room.
export function isValidUtcTimestamp(value: string): boolean {
  if (value.length < 20 || value.length > 30) {
    return false;
  }
  const match =
    /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2}):(\d{2})(?:\.(\d{1,9}))?Z$/.exec(value);
  if (match === null) {
    return false;
  }
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const hour = Number(match[4]);
  const minute = Number(match[5]);
  const second = Number(match[6]);
  if (year < 1 || year > 9999 || month < 1 || month > 12) {
    return false;
  }
  if (day < 1 || day > daysInMonth(year, month)) {
    return false;
  }
  if (hour > 23 || minute > 59 || second > 59) {
    return false;
  }
  if (year === 9999 && month === 12) {
    if (day > 30) {
      return false;
    }
    if (day === 30) {
      if (hour > 22) {
        return false;
      }
      if (hour === 22 && (minute > 0 || second > 0)) {
        return false;
      }
    }
  }
  return true;
}

export const runtimeUtcTimestampSchema = z.string().superRefine((value, ctx) => {
  if (!isValidUtcTimestamp(value)) {
    ctx.addIssue({
      code: z.ZodIssueCode.custom,
      message: "Invalid canonical RFC 3339 UTC timestamp",
    });
  }
});
