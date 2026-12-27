# Native tab groups — core model (WIP for upstream PR)

This branch (`feat/native-tab-groups`) implements tab groups natively in
Zephium's core item tree instead of as an overlay on the sidebar. It is based
on `origin/main` (`187420b5c`, Zephium 1.0.5).

## Design

Chromium keeps group membership inside the tab collection
(`TabGroupTabCollection` inside `TabStripCollection`). Zephium's equivalent
storage is the `Items` tree (`crates/zephium-core/src/items.rs`): a flat list of
`Item`s with `parent`, `placement` and `kind` (`Folder` or `Tab`).

Tab groups reuse that container mechanism:

- `ItemKind::Group(GroupState)` (`crates/zephium-core/src/item.rs`) is a
  container node whose children are the member tabs. Membership is the tree
  itself — there is no parallel group table to keep in sync.
- `GroupState { title: Option<String>, color: u8, collapsed: bool }` mirrors
  `tab_groups::TabGroupVisualData`. `color` indexes the nine Chromium
  `TabGroupColorId` values (grey, blue, red, yellow, green, pink, purple, cyan,
  orange), persisted as-is; out-of-range values clamp to grey on restore.
- `Items::insert` accepts a `Folder` or a `Group` as a parent, with the same
  placement and depth limits.
- Session persistence (`crates/zephium-core/src/session.rs`):
  `PersistedKind::Group { title, color, collapsed }` with `serde` defaults so
  older snapshots load unchanged and new snapshots stay readable by code that
  only knows folders and tabs. The legacy (v1) session writer in
  `crates/zephium-store/src/hub/compatibility.rs` refuses groups explicitly
  instead of silently flattening them.
- Projection to the frame (`crates/zephium-app/src/shell/projections.rs`):
  `SidebarNodeKindView::Group { title, color, collapsed }`
  (`crates/zephium-ipc`), so the sidebar renders a real group header node
  followed by its member tabs as children.

## Status

- [x] Core item kind, colour palette bound, persistence, projection, IPC type,
      frame binding type; workspace checks (`zephium-core`, `zephium-ipc`,
      `zephium-app`, `zephium-desktop`) pass.
- [x] Core operations (`crates/zephium-core/src/groups.rs`): `add_to_new_group`
      (sidebar order, contiguity, merges a selected group whole instead of
      splitting it, refuses pinned/Essentials), `add_to_existing_group`
      (before/after placement around the block, empties and drops the source
      group), `remove_from_group` (tabs land after the group, empty group is
      removed), `ungroup`, `set_group_visuals` (trimmed title, colour clamp,
      collapsed), `move_group_before`; 9 unit tests.
- [x] Shell wiring: `Command::{AddToNewGroup, AddToExistingGroup,
      RemoveFromGroup, Ungroup, SetTabGroupVisuals, MoveGroupTo}` (`api.rs`),
      handlers in `shell/groups.rs` over the core operations with focused
      profile/space scope checks (`Shell::group_in_focused_scope` in `scope.rs`),
      actor operation tracking; 4 shell tests (projection shows the group node
      with its children in order, visuals clamp/clear, add/remove/ungroup keep
      tabs open and drop empty groups, unknown ids rejected).
- [x] Desktop API: `tab_group_create`, `tab_group_add`, `tab_group_remove`,
      `tab_group_ungroup`, `tab_group_set_visuals`, `tab_group_move` Tauri
      commands (`CallerPolicy::Main`, bounded canonical ULID ids, title size cap),
      registered in `collect_commands!`; TypeScript bindings regenerated
      (`tabGroupCreate` … `tabGroupMove`). desktop 469 tests pass, clippy clean.
- [x] Sidebar UI (first pass): `sidebar-model.ts` admits `group` nodes as
      containers; `collapsedSidebarUnits` hides every member row of a collapsed
      group (header stays). New `GroupRow.svelte` renders the coloured pill with
      chevron and ellipsis title (`aria-expanded`, tooltip), left click toggles
      collapsed via `tabGroupSetVisuals`, right click opens a compact inline
      editor (title field with Enter/Escape, nine-colour swatch row, Ungroup) that
      commits on outside click. `group-colors.ts` holds the fixed Chromium
      `TabGroupColorId` palette order. `SpacePeek` shows groups as rows; GroupRow
      exposes New tab / Close group / Ungroup actions.
      svelte-check clean; stylelint/eslint/prettier clean; sidebar-model tests 6.
      Not yet: member indent bar/underline, native context menu entries.
- [x] New tab in group / Close group / expand on activation:
      `Items::add_to_existing_group_at_end` (Chromium `AddToExistingGroup(...,
      add_to_end=true)`); `Command::{NewTabInGroup, CloseGroup}` + shell handlers
      (`operation_new_tab_in_group` opens through the normal new-tab path, moves
      the tab to the group end and expands a collapsed group;
      `operation_close_group` closes each member through the ordinary `close`
      so closed-tab history records it). `Items::remove` now drops a group root
      when its last tab is removed (Chromium empty-group invariant).
      `operation_activate` expands the parent group of the activated tab.
      Desktop commands `tab_group_new_tab` / `tab_group_close` + bindings
      (`tabGroupNewTab`, `tabGroupClose`); GroupRow gains a hover `+` button and
      New tab / Close group editor actions. Tests: core groups 11 (incl. at_end
      and empty-group drop), shell groups 7, core lib 553, desktop lib 469.
- [~] Drag & drop (tabs into/out of/between groups): `Items::move_tab_beside`
      drives grouped drops through the existing sidebar reorder path
      (`SetTabEssential` with `essential: false` calls it): dropping before a
      grouped member joins that group at the member's position (from root or
      another group), dropping before a root item or the group node keeps the
      tab at root (extracting it), `None` appends at root end; an emptied source
      group disappears, and `move_tab_to_root` now prunes an emptied group too.
      RowDrag/Reorder: a group header row's drop slot resolves to the group id
      (`data-tab-group`) so the core decides; releasing directly on a header
      calls the new `join` hook → `tabGroupAdd`. Tests: core groups 13, shell
      groups 8, core lib 555, app lib 948.
      Still open: drop-target highlight/preview for tabs into headers, collapsed
      group hover auto-expand, cross-window group drag.
- [~] Whole-group drag in the UI (`frame`): `GroupRow` header drag with a 4px
      arm threshold (same as `RowDrag`), visual-only pill ghost
      (`session/group-drag.svelte.ts`, lifted to body), geometric root-slot
      resolution against other group headers and `data-depth="0"` tab rows
      (TabRow now exposes `data-depth`), insertion marker before/after the
      target row, commit via `Command::MoveGroupTo { group, before }` on
      release, cancel on Escape/pointercancel/blur with no model mutation, and
      click suppression after a drag so collapse does not toggle. Tests: shell
      groups 9 (new: move group before another group and before a root tab);
      frame: svelte-check 0/0, eslint/stylelint/prettier clean, vitest 6.
      Gaps vs Chromium: expanded groups are not temporarily collapsed during a
      header drag (no model mutation before release, so nothing to restore);
      folders are not root drop targets; modifier-based multi-tab group drag
      and cross-window detachment remain open.
- [x] Native tab context-menu group entries: `TabMenuContext` gains `groups`
      (other root groups of the open strip: id + title) and `grouped`;
      `build_tab_menu` adds "Add Tab to New Group", "Add Tab to Existing
      Group ▸ <group>" (own group skipped) and "Remove from Group" while
      grouped. Actions `tabmenu.group.new`, `tabmenu.group.add.<id>`,
      `tabmenu.group.remove` dispatch `AddToNewGroup` (colour rotates through
      the Chromium palette by existing group count: `1 + groups % 8`),
      `AddToExistingGroup`, `RemoveFromGroup`; ids must parse as ULIDs.
      Frame `tabMenuContext` derives `groups`/`grouped` from `state.nodes`.
      `native_*` labels added to en.json/ru.json (`menu_text` test enforces
      English). Verified: desktop lib 469 passed, clippy clean; bindings
      regenerated (`TabMenuGroup`); frame svelte-check 0/0, eslint/prettier
      clean.
      Not yet: "Change group", "Create group from selected tabs"; header
      menu items beyond the inline editor (title/colour/New tab/Close
      group/Ungroup), e.g. Move group to new window; saved groups.
- [x] Session restore hardening + tests (`zephium-core`): `Items::insert`
      refuses a group nested in any parent and a group outside Today
      (Essentials/Pinned), matching the group invariants at the model
      boundary; `session::restore` drops a group node stored nested or outside
      Today and restores its children as ungrouped root tabs instead of
      losing them, trims titles before bounding (whitespace-only becomes
      None), clamps colour and keeps collapsed. Tests: round trip preserves
      group title/colour/collapsed and member order and re-snapshots to one
      identical group; invalid colour/title clamping; nested and Favorites
      groups flatten; insert refusal. Core lib 559, app lib 949, clippy clean.
      Not yet: live restart verification through the desktop shell; closed
      group restore (Tab Restore analogue); saved groups.
- [x] Multi-selection grouping (`TabSelectionBar`): "Group selected tabs"
      button (`FolderAddIcon`) enabled when at least two selected tabs are at
      the root of Today or already in a Today group (Essentials, pinned tabs
      and folder members are excluded); colour rotates by existing root groups
      (`1 + groups % 8`); selection clears on success and
      `tab_selection_failed` is shown otherwise. `tab_selection_group` added to
      en/ru. Verified: typecheck 0/0, eslint/stylelint/prettier clean,
      TabSelection component tests 24 passed, sidebar-model 6 passed.
      Not yet: auto-opening the editor after creating a group from the menu.
- [x] Живая сборка/старт (2026-12-27): `pnpm --dir frame run build` (1.29s) +
      `tauri build --debug --no-bundle --config tauri.dev.conf.json` (MSVC,
      `CARGO_BUILD_TARGET=x86_64-pc-windows-msvc`, 2m18s warm) →
      `target/x86_64-pc-windows-msvc/debug/zephium-desktop.exe`. Запуск под
      изолированным identifier `app.zephium.dev`: PID жив, `MainWindowTitle =
      Zephium`, дочерние `msedgewebview2`, создан профиль
      `%APPDATA%/app.zephium.dev` (`meta.sqlite`, `web-content`);
      закрыт через `CloseMainWindow`. Профиль/бинарь владельца
      (`app.zephium`, `%LOCALAPPDATA%/Zephium`) не изменены. В debug-профиле
      `zephium.log` не появился — лог-путь проверить отдельно.
      Не проверено интерактивно: создание групп, drag, рестарт сессии с
      группами, установка release-сборки.
- [ ] Session restore tests and interaction tests.
- [ ] Retire the old sidebar overlay approach.

## Compatibility

- Existing folders and tabs are untouched: `Folder` serialization is unchanged.
- `PersistedKind::Group` is additive; unknown variants would fail only in the
  legacy compatibility writer, which returns a structured error.
- Palette values come from Chromium's `TabGroupColorId` and must never be
  renumbered.
