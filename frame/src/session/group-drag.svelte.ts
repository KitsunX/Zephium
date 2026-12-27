import { commands } from "$shared/ipc/bindings";
import { settle } from "$domain/operations";

/** Visual-only card that follows the pointer while a group header is dragged. */
export type GroupGhost = {
  id: string;
  label: string;
  color: number;
  x: number;
  y: number;
};

let ghost = $state<GroupGhost | null>(null);
let failed = $state(false);
let pending = false;

export const groupGhost = () => ghost;
export const groupMoveFailed = () => failed;

export function show(id: string, label: string, color: number, x: number, y: number) {
  failed = false;
  ghost = { id, label, color, x, y };
}

export function follow(x: number, y: number) {
  if (ghost === null) return;
  ghost = { ...ghost, x, y };
}

export function end() {
  ghost = null;
}

/** Commits a whole-group reorder: `before` is the root row the group lands
 *  before (a group id or a root tab id), or null for the end of the strip. */
export async function move(id: string, before: string | null) {
  if (pending) return;
  pending = true;
  failed = false;
  try {
    const result = await settle(commands.tabGroupMove(id, before), 5000);
    if (result.outcome === "failed" || result.outcome === "rejected") throw new Error("settlement");
  } catch {
    failed = true;
  } finally {
    pending = false;
  }
}
