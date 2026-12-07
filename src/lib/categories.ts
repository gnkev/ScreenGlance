import type { Category } from "../types/api";

/** Every category, in menu order. Must match Rust `identity::categories::ALL`. */
export const CATEGORIES: readonly Category[] = [
  "Games",
  "Coding",
  "Social",
  "Browsing",
  "Entertainment",
  "Productivity",
  "Other",
];

/** Soft pastel per category (SPEC §9), used for chips and, later, charts. */
export const CATEGORY_COLORS: Record<Category, string> = {
  Games: "#ff8fab",
  Coding: "#7fb2ff",
  Social: "#6fd8b8",
  Browsing: "#ffc46b",
  Entertainment: "#c49bff",
  Productivity: "#93dd78",
  Other: "#b5b1c7",
};
