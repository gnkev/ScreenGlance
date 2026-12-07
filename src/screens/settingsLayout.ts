/**
 * Where each Settings card sits: two columns, each a list of cards from top
 * to bottom. The user can rearrange them; the order is kept in the
 * dashboard's localStorage (only a list of card names, nothing personal).
 */

export const CARD_IDS = ["tracking", "widget", "general", "ignore", "data", "about"] as const;
export type CardId = (typeof CARD_IDS)[number];
export type Layout = [CardId[], CardId[]];

/** The tall Widget card has the right column; the rest stack on the left. */
export const DEFAULT_LAYOUT: Layout = [
  ["tracking", "general", "data", "about"],
  ["widget", "ignore"],
];

const KEY = "screenglance.settingsLayout";

const isCard = (value: unknown): value is CardId => CARD_IDS.includes(value as CardId);

/**
 * The saved layout, cleaned up: unknown cards are dropped, duplicates kept
 * once, and cards added in a later version go where the default puts them.
 */
export function loadLayout(): Layout {
  let saved: unknown;
  try {
    saved = JSON.parse(localStorage.getItem(KEY) ?? "null");
  } catch {
    saved = null;
  }
  if (!Array.isArray(saved) || saved.length !== 2) return copy(DEFAULT_LAYOUT);
  const seen = new Set<CardId>();
  const layout: Layout = [[], []];
  saved.forEach((column: unknown, c) => {
    if (!Array.isArray(column)) return;
    for (const id of column) {
      if (isCard(id) && !seen.has(id)) {
        seen.add(id);
        layout[c].push(id);
      }
    }
  });
  DEFAULT_LAYOUT.forEach((column, c) => {
    for (const id of column) if (!seen.has(id)) layout[c].push(id);
  });
  return layout;
}

export function saveLayout(layout: Layout) {
  try {
    if (sameLayout(layout, DEFAULT_LAYOUT)) localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, JSON.stringify(layout));
  } catch {
    // Storage full or unavailable: the layout just isn't remembered.
  }
}

/** Forgets the saved layout (used when all data and settings are deleted). */
export function forgetLayout() {
  try {
    localStorage.removeItem(KEY);
  } catch {
    // Nothing saved.
  }
}

export function sameLayout(a: Layout, b: Layout) {
  return a.every((column, c) => column.join() === b[c].join());
}

function copy(layout: Layout): Layout {
  return [[...layout[0]], [...layout[1]]];
}

/**
 * Moves `id` to `column`, before the card now at `index` there. The index
 * counts the column's cards without `id`, as a drop target sees them.
 */
export function moveCard(layout: Layout, id: CardId, column: 0 | 1, index: number): Layout {
  const next = copy(layout);
  next[0] = next[0].filter((card) => card !== id);
  next[1] = next[1].filter((card) => card !== id);
  next[column].splice(Math.max(0, Math.min(index, next[column].length)), 0, id);
  return next;
}

/** One step with the keyboard: up or down in its column, or across to the other one. */
export function stepCard(
  layout: Layout,
  id: CardId,
  direction: "up" | "down" | "left" | "right",
): Layout {
  const column = layout[0].includes(id) ? 0 : 1;
  const index = layout[column].indexOf(id);
  switch (direction) {
    case "up":
      return moveCard(layout, id, column, index - 1);
    case "down":
      return moveCard(layout, id, column, index + 1);
    case "left":
      return column === 0 ? layout : moveCard(layout, id, 0, index);
    case "right":
      return column === 1 ? layout : moveCard(layout, id, 1, index);
  }
}

/** One column for narrow windows: the two columns taken row by row. */
export function singleColumn(layout: Layout): CardId[] {
  const out: CardId[] = [];
  for (let i = 0; i < Math.max(layout[0].length, layout[1].length); i++) {
    if (layout[0][i]) out.push(layout[0][i]);
    if (layout[1][i]) out.push(layout[1][i]);
  }
  return out;
}
