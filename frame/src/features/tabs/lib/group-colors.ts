/**
 * Chromium `TabGroupColorId` palette. The numeric ids are persisted (session
 * and state restore), so the order is fixed and must never be renumbered:
 * 0 grey, 1 blue, 2 red, 3 yellow, 4 green, 5 pink, 6 purple, 7 cyan, 8 orange.
 * Out-of-range stored values fall back to grey.
 */
export type TabGroupColor = {
  name: string;
  /** Pill/underline fill. */
  base: string;
  /** Text drawn on `base`; dark ink keeps contrast on every bright hue. */
  ink: string;
};

export const TAB_GROUP_COLORS: readonly TabGroupColor[] = [
  { name: "Grey", base: "#9aa0a6", ink: "#16191d" },
  { name: "Blue", base: "#5c9bff", ink: "#06142e" },
  { name: "Red", base: "#ff6b6b", ink: "#2b0707" },
  { name: "Yellow", base: "#f7c948", ink: "#2b2104" },
  { name: "Green", base: "#5cc879", ink: "#06210d" },
  { name: "Pink", base: "#ff86c8", ink: "#2a0719" },
  { name: "Purple", base: "#b48cff", ink: "#170829" },
  { name: "Cyan", base: "#4fd1dc", ink: "#04262a" },
  { name: "Orange", base: "#ffa04d", ink: "#2b1204" },
];

export const TAB_GROUP_COLOR_COUNT = TAB_GROUP_COLORS.length;

export function tabGroupColor(color: number): TabGroupColor {
  const index = Number.isFinite(color) ? Math.trunc(color) : 0;
  return TAB_GROUP_COLORS[Math.min(Math.max(index, 0), TAB_GROUP_COLOR_COUNT - 1)]!;
}
