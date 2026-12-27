<script lang="ts">
  import { ArrowRight01Icon } from "@hugeicons/core-free-icons";
  import { onDestroy } from "svelte";
  import { commands } from "$shared/ipc/bindings";
  import { settle } from "$domain/operations";
  import Icon from "$shared/ui/Icon";
  import { TAB_GROUP_COLORS, tabGroupColor } from "../lib/group-colors";
  import * as groupDrag from "$session/group-drag.svelte";

  let {
    groupId,
    title,
    color,
    collapsed,
    depth,
    motionKey,
    class: className = "",
  }: {
    groupId: string;
    title: string | null;
    color: number;
    collapsed: boolean;
    depth: number;
    motionKey?: string;
    class?: string;
  } = $props();

  let editing = $state(false);
  let draft = $state("");
  let editor = $state<HTMLDivElement>();
  let titleInput = $state<HTMLInputElement>();

  const palette = $derived(tabGroupColor(color));
  const label = $derived(title ?? "Tab group");
  const indent = $derived(`${8 + Math.min(depth, 8) * 13}px`);

  $effect(() => {
    if (editing) titleInput?.focus();
  });

  onDestroy(() => finishDrag(false));

  let drag: { x: number; y: number; pointer: number; armed: boolean } | null = null;
  let dropBefore: string | null = null;
  let dropMark: HTMLElement | null = null;
  let suppressClick = false;

  function clearDropMark() {
    if (dropMark !== null) {
      delete dropMark.dataset.groupDrop;
      dropMark = null;
    }
  }

  /** Root-level rows a whole group can be dropped beside: other group headers
   *  and top-level tabs, in on-screen order. */
  function rootRows(): { el: HTMLElement; id: string; top: number; middle: number }[] {
    const rows: { el: HTMLElement; id: string; top: number; middle: number }[] = [];
    for (const el of document.querySelectorAll<HTMLElement>('[data-motion-key][data-depth="0"]')) {
      if (el.getClientRects().length === 0) continue;
      if (el.dataset.tabGroup === groupId) continue;
      const id = el.dataset.tabGroup ?? el.dataset.zephiumTabId ?? null;
      if (id === null) continue;
      const rect = el.getBoundingClientRect();
      rows.push({ el, id, top: rect.top, middle: rect.top + rect.height / 2 });
    }
    return rows.sort((a, b) => a.top - b.top);
  }

  function dropPoint(y: number): {
    before: string | null;
    mark: HTMLElement | null;
    after: boolean;
  } {
    const rows = rootRows();
    let index = 0;
    for (const row of rows) {
      if (row.middle <= y) index += 1;
    }
    if (index < rows.length)
      return { before: rows[index]!.id, mark: rows[index]!.el, after: false };
    const last = rows.at(-1);
    return { before: null, mark: last?.el ?? null, after: last !== undefined };
  }

  function detachDragListeners() {
    window.removeEventListener("pointermove", onDragMove);
    window.removeEventListener("pointerup", onDragUp);
    window.removeEventListener("pointercancel", onDragCancel);
    window.removeEventListener("keydown", onDragKey, true);
    window.removeEventListener("blur", onDragCancel);
  }

  function finishDrag(commit: boolean) {
    if (drag === null) return;
    const armed = drag.armed;
    const before = dropBefore;
    drag = null;
    dropBefore = null;
    clearDropMark();
    detachDragListeners();
    if (!armed) return;
    document.body.style.cursor = "";
    groupDrag.end();
    suppressClick = true;
    setTimeout(() => {
      suppressClick = false;
    }, 200);
    if (commit) void groupDrag.move(groupId, before);
  }

  function onDragMove(event: PointerEvent) {
    if (drag === null || event.pointerId !== drag.pointer) return;
    if (!drag.armed) {
      if (Math.abs(event.clientX - drag.x) + Math.abs(event.clientY - drag.y) <= 4) return;
      drag.armed = true;
      groupDrag.show(groupId, label, color, event.clientX, event.clientY);
      document.body.style.cursor = "grabbing";
    }
    groupDrag.follow(event.clientX, event.clientY);
    const point = dropPoint(event.clientY);
    dropBefore = point.before;
    clearDropMark();
    if (point.mark !== null) {
      point.mark.dataset.groupDrop = point.after ? "after" : "before";
      dropMark = point.mark;
    }
  }

  function onDragUp(event: PointerEvent) {
    if (drag === null || event.pointerId !== drag.pointer) return;
    finishDrag(true);
  }

  function onDragCancel() {
    finishDrag(false);
  }

  function onDragKey(event: KeyboardEvent) {
    if (event.key !== "Escape") return;
    event.preventDefault();
    event.stopPropagation();
    finishDrag(false);
  }

  function onHeaderPointerDown(event: PointerEvent) {
    if (event.button !== 0 || editing) return;
    if (drag !== null) finishDrag(false);
    drag = { x: event.clientX, y: event.clientY, pointer: event.pointerId, armed: false };
    window.addEventListener("pointermove", onDragMove);
    window.addEventListener("pointerup", onDragUp);
    window.addEventListener("pointercancel", onDragCancel);
    window.addEventListener("keydown", onDragKey, true);
    window.addEventListener("blur", onDragCancel);
  }

  function toggle() {
    if (editing) return;
    if (suppressClick) {
      suppressClick = false;
      return;
    }
    void settle(commands.tabGroupSetVisuals(groupId, null, null, !collapsed));
  }

  function openEditor(event: MouseEvent) {
    event.preventDefault();
    event.stopPropagation();
    draft = title ?? "";
    editing = true;
  }

  function pickColor(index: number) {
    if (index === color) return;
    void settle(commands.tabGroupSetVisuals(groupId, null, index, null));
  }

  function commitTitle() {
    const next = draft.trim();
    if ((next.length > 0 ? next : null) === title) return;
    void settle(commands.tabGroupSetVisuals(groupId, next, null, null));
  }

  function closeEditor(save: boolean) {
    if (!editing) return;
    if (save) commitTitle();
    editing = false;
  }

  function ungroup() {
    editing = false;
    void settle(commands.tabGroupUngroup(groupId));
  }

  function addTab() {
    editing = false;
    void settle(commands.tabGroupNewTab(groupId));
  }

  function closeGroup() {
    editing = false;
    void settle(commands.tabGroupClose(groupId));
  }

  function onWindowPointerDown(event: PointerEvent) {
    if (!editing) return;
    if (editor && event.target instanceof Node && editor.contains(event.target)) return;
    closeEditor(true);
  }

  function onInputKey(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      closeEditor(false);
    } else if (event.key === "Enter") {
      event.preventDefault();
      closeEditor(true);
    }
  }
</script>

<svelte:window onpointerdown={editing ? onWindowPointerDown : undefined} />

<li class={className} data-motion-key={motionKey} data-tab-group={groupId} data-depth={depth}>
  <div class="group-head">
    <button
      type="button"
      class="group-row"
      style:padding-inline-start={indent}
      aria-expanded={!collapsed}
      aria-label={collapsed ? `${label}, collapsed` : `${label}, expanded`}
      title={label}
      onclick={toggle}
      oncontextmenu={openEditor}
      onpointerdown={onHeaderPointerDown}
    >
      <span class="group-pill" style:background={palette.base} style:color={palette.ink}>
        <span class="group-chevron" data-expanded={!collapsed}>
          <Icon icon={ArrowRight01Icon} size={11} />
        </span>
        <span class="group-label">{label}</span>
      </span>
    </button>
    <button
      type="button"
      class="group-add"
      aria-label="New tab in group"
      title="New tab in group"
      onclick={addTab}
    >
      +
    </button>
  </div>

  {#if editing}
    <div class="group-editor" bind:this={editor} role="dialog" aria-label="Edit tab group">
      <input
        bind:this={titleInput}
        class="group-title-input"
        type="text"
        value={draft}
        placeholder="Group name"
        maxlength="120"
        oninput={(event) => (draft = event.currentTarget.value)}
        onkeydown={onInputKey}
      />
      <div class="group-swatches" role="radiogroup" aria-label="Group colour">
        {#each TAB_GROUP_COLORS as swatch, index (swatch.name)}
          <button
            type="button"
            class="group-swatch"
            class:selected={index ===
              Math.min(Math.max(Math.trunc(color), 0), TAB_GROUP_COLORS.length - 1)}
            style:background={swatch.base}
            aria-label={swatch.name}
            aria-checked={index === color}
            role="radio"
            onclick={() => pickColor(index)}
          ></button>
        {/each}
      </div>
      <div class="group-actions">
        <button type="button" class="group-action" onclick={addTab}>New tab</button>
        <button type="button" class="group-action" onclick={closeGroup}>Close group</button>
        <button type="button" class="group-action" onclick={ungroup}>Ungroup</button>
      </div>
    </div>
  {/if}
</li>

<style>
  li {
    position: relative;
    list-style: none;
  }

  .group-head {
    position: relative;
    display: flex;
    align-items: center;
  }

  .group-add {
    position: absolute;
    inset-inline-end: 4px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    padding: 0;
    border: none;
    border-radius: var(--radius-control-compact);
    background: transparent;
    color: var(--color-muted);
    font: inherit;
    line-height: 1;
    cursor: pointer;
    opacity: 0;
    transition: opacity 120ms ease;
  }

  .group-add:hover {
    background: var(--color-raise);
    color: var(--color-text);
  }

  .group-add:focus-visible {
    outline: 2px solid var(--color-accent);
    outline-offset: 1px;
    opacity: 1;
  }

  .group-head:hover .group-add {
    opacity: 1;
  }

  .group-row {
    display: flex;
    align-items: center;
    width: 100%;
    padding-block: 2px;
    padding-inline-end: 8px;
    background: none;
    border: none;
    color: inherit;
    font: inherit;
    cursor: pointer;
    text-align: start;
  }

  .group-pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    max-width: 100%;
    min-height: 22px;
    padding: 2px 9px 2px 5px;
    border-radius: var(--radius-capsule);
    font-size: 0.86em;
    font-weight: 600;
    line-height: 1.25;
    transition: filter 120ms ease;
  }

  .group-row:hover .group-pill {
    filter: brightness(1.08);
  }

  .group-row:focus-visible {
    outline: none;
  }

  .group-row:focus-visible .group-pill {
    outline: 2px solid var(--color-text);
    outline-offset: 1px;
  }

  .group-chevron {
    display: inline-flex;
    flex: 0 0 auto;
    transition: transform 140ms ease;
  }

  .group-chevron[data-expanded="true"] {
    transform: rotate(90deg);
  }

  .group-label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .group-editor {
    position: absolute;
    inset-inline-start: 12px;
    top: calc(100% + 4px);
    z-index: 40;
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 220px;
    padding: 10px;
    border: 1px solid var(--color-border-strong);
    border-radius: var(--radius-card);
    background: var(--color-raised);
    color: var(--color-text);
    box-shadow: var(--shadow-card);
  }

  .group-title-input {
    width: 100%;
    padding: 5px 8px;
    border: 1px solid var(--color-border-strong);
    border-radius: var(--radius-control-compact);
    background: var(--color-card);
    color: inherit;
    font: inherit;
  }

  .group-title-input:focus {
    outline: 2px solid var(--color-accent);
    outline-offset: -1px;
  }

  .group-swatches {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .group-swatch {
    width: 18px;
    height: 18px;
    padding: 0;
    border: 2px solid transparent;
    border-radius: 50%;
    cursor: pointer;
  }

  .group-swatch.selected {
    border-color: var(--color-text);
  }

  .group-swatch:focus-visible {
    outline: 2px solid var(--color-accent);
    outline-offset: 1px;
  }

  .group-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .group-action {
    padding: 4px 8px;
    border: none;
    border-radius: var(--radius-control-compact);
    background: transparent;
    color: inherit;
    font: inherit;
    cursor: pointer;
    opacity: 0.85;
  }

  .group-action:hover {
    background: var(--color-raise);
  }

  @media (prefers-reduced-motion: reduce) {
    .group-pill,
    .group-chevron,
    .group-add {
      transition: none;
    }
  }
</style>
