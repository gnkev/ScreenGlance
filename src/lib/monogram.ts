/**
 * Fallback icons (SPEC §5): a squircle with the app's initials on a pastel
 * picked from a fixed palette by hashing the exe name, so the same app
 * always gets the same colour.
 */

const PALETTE = [
  "#ffb3c1",
  "#ffcf9e",
  "#f6e58d",
  "#b8e994",
  "#9fe3d6",
  "#a8d0ff",
  "#c3b5ff",
  "#f5b8f0",
] as const;

/** FNV-1a: a tiny, stable string hash. `Math.imul` keeps it in 32 bits. */
function hash(text: string): number {
  let h = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) {
    h ^= text.charCodeAt(i);
    h = Math.imul(h, 0x01000193);
  }
  return h >>> 0;
}

export function monogramColor(exeName: string): string {
  return PALETTE[hash(exeName.toLowerCase()) % PALETTE.length];
}

/** "Visual Studio Code" → "VS", "Discord" → "D", "7-Zip" → "7Z". */
export function initials(name: string, max: 1 | 2 = 2): string {
  const words = name.split(/[\s\-_.:]+/).filter((w) => /[\p{L}\p{N}]/u.test(w));
  // Array.from splits by character, so emoji and accented letters stay whole.
  const letters = words.slice(0, max).map((w) => Array.from(w)[0]);
  return (letters.length > 0 ? letters.join("") : "?").toUpperCase();
}
