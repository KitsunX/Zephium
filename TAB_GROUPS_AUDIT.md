# TAB_GROUPS_AUDIT.md — Zephium native tab groups

Audit of the Zephium checkout on branch `feat/native-tab-groups`, written for
the “ZEPHIUM — NATIVE TAB GROUPS” work. Every file and symbol named below was
read in this checkout; anything not checked is marked as an assumption or gap.

- Repository: `KitsunX/Zephium` (fork), upstream `zephium-browser/Zephium`.
- Base: `origin/main` at `187420b5c` (Zephium 1.0.5).
- Audited HEAD: `d6f0e22fb49d791c16856bb84a124e9fb5cbd911`
  (`docs: record isolated dev-identifier debug build and live startup smoke`).
- Work branch: `feat/native-tab-groups`; 36 files, +3277/−46 against the base.
- Timing note: implementation began before this document existed (the plan
  lived in `docs/native-tab-groups.md`). This audit records the architecture as
  actually observed and maps the Chromium concepts from the specification to
  the real Zephium components; it does not retroactively claim that every
  upstream Chromium class exists here.

## 1. Browser-core architecture (observed)

Zephium is **not Chromium**. There is no C++ browser core, no
`TabStripModel`, `TabGroupModel`, `TabGroupTabCollection`, `TabStripCollection`,
`TabCollection`, `TabDragController`, `BoundsAnimator`, `TabRestoreService` or
`SavedTabGroupService` in the tree. Page content is rendered by the OS webview
through `wry` (WebView2 on Windows).

Rust workspace crates relevant to tabs:

| Crate | Role |
|---|---|
| `crates/zephium-core` | Authoritative item tree (`Items`), spaces/profiles, navigation state, session snapshot/restore, splits. Group model lives here (`item.rs`, `items.rs`, `groups.rs`, `session.rs`). |
| `crates/zephium-app` | `Shell`: operations over core state, focused-window/profile/space scope checks (`shell/scope.rs`), sidebar projections (`shell/projections.rs`), persistence hand-off (`shell/persistence.rs`), bootstrap (`shell/bootstrap.rs`). Group command handlers live in `shell/groups.rs`. |
| `crates/zephium-ipc` | Wire types shared with the frame (`SidebarNodeKindView`, operation admission). |
| `crates/zephium-store` | Actor + SQLite storage; `save_session` / `load_session` into `meta.sqlite` with snapshot backup (`hub/session.rs`); legacy-session compatibility (`hub/compatibility.rs`); session admissibility (`actor.rs`). |
| `crates/zephium-engine` | Webview integration (wry / WebView2, `webview2-com 0.38`), native content views, probes. |
| `desktop` (`zephium-desktop`) | Tauri app: `desktop/src/lib.rs` exposes `#[tauri::command]` wrappers, native menus and menu actions; `desktop/src/mini.rs` builds/controls mini windows. |

## 2. Versions (from `Cargo.lock`, `frame/package.json`, installed Edge)

| Component | Version |
|---|---|
| Zephium base | 1.0.5 (`187420b5c`) |
| `tauri` | 2.11.3 |
| `tao` | 0.35.3 |
| `wry` | 0.55.1 |
| `webview2-com` | 0.38 |
| `webkit2gtk` | 2.0.2 |
| `@tauri-apps/api` | 2.12.5 |
| `@tauri-apps/cli` | 2.12.6 |
| `svelte` | 5.58.0 |
| `vite` | 8.3.8 |
| `vitest` | 4.1.12 |
| `@inlang/paraglide-js` | ^2.25.0 |
| Rust toolchain | 1.95.0 MSVC (`cargo-msvc.cmd` wrapper, `CARGO_BUILD_TARGET=x86_64-pc-windows-msvc`) |
| Microsoft Edge present on host | 159.0.4402.78 (`msedge.exe` file version; interactive scenarios not run — see §10) |

Chromium version: **not applicable** — Zephium does not embed Chromium.
Chromium sources referenced by the specification (`components/tabs/public/`,
`chrome/browser/ui/views/tabs/`, `components/saved_tab_groups/`) are used only
as the architectural model and mapped in §11.

## 3. Build system

- Cargo workspace (root `Cargo.toml`, `rust-toolchain.toml`, `deny.toml`,
  `xtask`).
- Frontend: pnpm workspace; `frame` builds with Vite + Paraglide i18n
  (`pnpm --dir frame run build`, `pnpm run typecheck` = i18n + svelte-check +
  tsc6; `vitest` unit and component projects).
- Desktop: Tauri CLI (`desktop/package.json`: `tauri dev --config
  tauri.dev.conf.json`, `tauri build`). `desktop/tauri.conf.json` runs
  `pnpm --dir ../frame build` as `beforeBuildCommand`, embeds `../frame/dist`.
- Windows tests/builds in this environment go through
  `C:/Users/craft/src/team/scripts/cargo-msvc.cmd` (vcvars64 + toolchain +
  `CARGO_BUILD_TARGET`).
- Verified build paths (2026-12-27):
  - `pnpm --dir frame run build` — OK, 1.29 s.
  - `tauri build --debug --no-bundle --config tauri.dev.conf.json` (MSVC,
    x86_64-pc-windows-msvc) — OK, 2m18s warm →
    `target/x86_64-pc-windows-msvc/debug/zephium-desktop.exe` with identifier
    `app.zephium.dev` (isolated profile `%APPDATA%/app.zephium.dev`).

## 4. Windows

- **One main browser window.** `desktop/src/lib.rs` uses `MAIN_LABEL = "main"`;
  the window is created from the Tauri config (`create: false`,
  `url: browser.html`) and shown by `show_initialized_main_window`.
- **Mini windows.** `Placement::Mini { profile }` items live in one mini window
  each; `desktop/src/mini.rs` builds them with
  `tauri::WebviewWindowBuilder::new` (`build`, `place`, `close`, `project`,
  `mini_action`). The mini window hosts one page plus toolbar
  (`api.rs`: “Moves the page into the main window as a tab and closes the
  window”).
- **No multi-main-window / multi-tab-strip support exists**, and there is no
  “move tab to new window” command in `crates/zephium-app/src/api.rs` or
  `shell/operations.rs`.
- Consequence for the specification: Edge scenarios 13 (detach group to a new
  window), 14 (move group into an existing window), 25 (simultaneous multiple
  windows) and §32–§33 (drag a group across windows) have **no target
  architecture in Zephium**. Implementing them would require new multi-window
  browser support (new windows each owning an `Items`/active-tab view of the
  same profile/space model), which is out of scope of the tab-group model and
  is recorded as a blocking architectural gap rather than faked with mini
  windows (a mini window cannot host a group).

## 5. Tab model and operations

`crates/zephium-core/src/item.rs` / `items.rs`:

- `Items` is a flat `HashMap<ItemId, Item>` plus `roots: HashMap<Placement,
  Vec<ItemId>>` and `children: HashMap<ItemId, Vec<ItemId>>`.
  `Item { id, parent, placement, kind }`.
- `Placement`: `Favorites { space }`, `Space { space, section }` (`Today`,
  pinned, …), `Mini { profile }`.
- `ItemKind` (this branch): `Folder { name }`, `Group(GroupState)`,
  `Tab(TabState)`, `BrowserTab { page }`.
- A group is a **container node whose children are its member tabs**
  (Chromium’s `TabGroupTabCollection` analogue). Membership is the tree; there
  is no second group table or parallel tab list.
- `GroupState { title: Option<String>, color: u8, collapsed: bool }` —
  `TabGroupVisualData` analogue. `TAB_GROUP_COLOR_COUNT = 9`; order matches
  `tab_groups::TabGroupColorId` (grey 0, blue 1, red 2, yellow 3, green 4,
  pink 5, purple 6, cyan 7, orange 8) and must never be renumbered.
- `Items::insert` rejects a `Group` with a parent (no nested groups) and a
  `Group` outside `Placement::Space { section: Today }` (no pinned/Essentials
  groups). Parent validation permits `Folder` or `Group` containers with the
  same placement and the `MAX_ITEM_TREE_DEPTH` bound.

Group operations implemented in `crates/zephium-core/src/groups.rs` (681
lines): `add_to_new_group`, `add_to_existing_group`,
`add_to_existing_group_at_end`, `remove_from_group`, `ungroup`,
`set_group_visuals`, `move_group_before`; tab moves through
`Items::move_tab_beside` / `move_tab_to_root` (`items.rs`). Empty group roots
are dropped by `Items::remove`.

### Invariants mapping (§8 of the specification)

| # | Invariant | Where enforced |
|---|---|---|
| 1 | A tab belongs to at most one group | children map + single `parent` field; moves detach first (`detach_tab`) |
| 2 | No nested groups | `Items::insert` refuses parented `Group`; group ops only accept tab children |
| 3 | Group tabs contiguous | group is one container node; members are its children |
| 4 | Stable intra-group order | `children[group]` order preserved by all ops; multi-select uses sidebar order |
| 5 | Empty active group removed | `Items::remove` drops emptied group root; add/remove/move prune |
| 6 | Close ≠ ungroup | `Command::CloseGroup` closes tabs via `Shell::close`; `Ungroup` moves children out without closing |
| 7 | Collapse doesn’t close tabs | collapse is only `GroupState.collapsed`; frame hides rows |
| 8 | Collapse doesn’t unload WebContents | no native call is made on collapse; tabs keep their content state |
| 9 | Moves don’t recreate WebContents | moves only reorder `Items`; projections update |
| 10 | Group move preserves tab state | `move_group_before` moves the container node only |
| 11 | Restore creates no duplicates | `session::restore` rebuilds from ids; idempotence covered by a session test |
| 12 | Pinned rules intact | group ops refuse pinned/Essentials; pinning routes through `move_tab_beside` and prunes emptied source group |

Atomicity: every shell command performs one in-memory mutation and one
`commit`, so observers project only the final state
(`crates/zephium-app/src/shell/groups.rs`).

### Application/API surface

- `crates/zephium-app/src/api.rs` commands: `AddToNewGroup { tabs, color }`,
  `AddToExistingGroup { tabs, group }`, `RemoveFromGroup { tabs }`,
  `Ungroup { group }`, `SetTabGroupVisuals { group, title, color, collapsed }`,
  `MoveGroupTo { group, before }`, `NewTabInGroup { group }`,
  `CloseGroup { group }`; `SetTabEssential { essential: false, before }` now
  accepts a group node or a group member as `before` and routes to
  `move_tab_beside` (Chromium `MoveWebContentsAt` + `EnsureGroupContiguity`
  semantics: drop before a root → leaves group; drop before a member → joins
  that group at that position).
- `crates/zephium-app/src/shell/groups.rs`: `operation_*` handlers; focused
  scope checks via `Shell::group_in_focused_scope` (`shell/scope.rs`).
- `desktop/src/lib.rs`: Tauri commands `tab_group_create`, `tab_group_add`,
  `tab_group_remove`, `tab_group_ungroup`, `tab_group_set_visuals`,
  `tab_group_move`, `tab_group_new_tab`, `tab_group_close` (canonical ULID ids
  via `parse_group_id`, `MAX_GROUP_TABS = 1024`, `MAX_GROUP_TITLE_BYTES =
  1024`, `CallerPolicy::Main`). Tab context menu gains “Add Tab to New Group”,
  “Add Tab to Existing Group ▸”, “Remove from Group” (`tabmenu.group.*`,
  `TabMenuArmed { id, capture, group_color }`, `TabMenuContext { groups,
  grouped }`), labels in `desktop/src/menu_text.rs` mapped to `en.json`/`ru.json`.
- Frame bindings: `frame/src/shared/ipc/bindings.ts` (`tabGroupCreate` …
  `tabGroupNewTab`, `tabGroupClose`, `TabMenuGroup`, group context fields).

## 6. Session restore

- `crates/zephium-core/src/session.rs`: `snapshot` /
  `snapshot_with_recently_closed` serialise `SessionState`; `restore` validates
  every reference and drops dangling data. Group persistence:
  `PersistedKind::Group { title, color, collapsed }` with serde defaults (old
  snapshots load; new snapshots keep folder/tab readers working).
- Hardening added on this branch: a `Group` stored nested or outside Today is
  dropped and its children are restored **ungrouped** on the root of their
  section (tabs survive a damaged snapshot); titles are trimmed before bounding
  (blank → `None`), colours clamp to `TAB_GROUP_COLOR_COUNT - 1`, `collapsed`
  preserved. New tests: round trip + single-group re-snapshot, colour/title
  clamping, nested/Favorites flattening, `Items::insert` refusal.
- `crates/zephium-store/src/actor.rs` validates session admissibility
  (including optional group titles against `MAX_NAME_BYTES`).
- `crates/zephium-store/src/hub/compatibility.rs`: the legacy v1 session writer
  refuses groups (`invalid_data("legacy session writer cannot encode tab
  groups")`) instead of flattening them.
- Storage: `zephium-app/src/shell/persistence.rs` (`publish_current_session`)
  → `store.save_session` (`actor.rs`) → `meta.sqlite` (`hub/session.rs`, with
  `session_snapshot_backup`); bootstrap path `shell/bootstrap.rs`
  (`session::restore`).
- Live restart with groups through the real profile: **not verified yet**;
  debug run created an empty `app.zephium.dev` profile.

## 7. UI architecture and vertical tabs

- Frame: Svelte 5 runes (`$state`, `$derived`) in `frame/src/...`; IPC through
  `commands.*` from `$shared/ipc/bindings` wrapped in `settle()` from
  `$domain/operations`.
- Zephium has **one tab presentation: the vertical sidebar list**. There is no
  horizontal TabStrip and no horizontal tabs view in the frame. The
  specification’s horizontal TabStrip vs vertical panel split therefore
  collapses to one model + one view; orientation independence is satisfied
  structurally (all group logic lives in `Items` and
  `frame/src/features/tabs/lib/sidebar-model.ts`, not in a strip view).
  `SpacePeek.svelte` renders a peek of a space (rows grouped like folders).
- Sidebar model: `sidebar-model.ts` admits `group` nodes as containers
  (`SidebarGroupEntry { key: "group:<id>", node, depth }`); collapsed groups
  hide their member rows via `collapsedSidebarUnits()` while tabs stay open
  (no active-tab exemption, matching Chromium’s `SetTabSlotVisibility`).
- Rendering: `GroupRow.svelte` (480 lines) — rounded colour pill, title with
  ellipsis + tooltip, rotating chevron, hover/focus states, left click toggles
  collapse (`tabGroupSetVisuals`), right click opens inline editor (title field
  with Enter/Escape/blur-commit, nine swatches palette immediately applying
  colour, actions New tab / Close group / Ungroup), hover `+` button
  (`tabGroupNewTab`), group drag by header (`group-drag.svelte.ts`,
  `data-depth="0"` drop targets, before/after marker
  `[data-group-drop]`, Escape cancels, 200 ms click suppression, drag ghost
  `.group-drag-card/.group-drag-pill` rendered in `TabList.svelte`).
- `TabList.svelte` renders `group` entries via `GroupRow`; `TabRow.svelte`
  exposes `data-depth` so root tabs are drop targets; child tabs of a group are
  rendered with existing depth indentation.
- `TabSelectionBar.svelte`: “Group selected tabs” button (`FolderAddIcon`)
  enabled for ≥2 selected tabs that are root Today tabs or members of a Today
  group; colour rotates `1 + rootGroups % 8`; clears selection on success;
  message key `tab_selection_group` (en/ru).
- Colours: `frame/src/features/tabs/lib/group-colors.ts` — fixed 9-entry
  palette in persisted order, invalid → grey fallback.

## 8. Drag & drop (custom DOM pointer system; no Chromium DnD)

Existing primitives reused: `frame/src/session/row-drag.svelte.ts`
(`RowDrag`, 4 px Manhattan arm threshold, ghost via `DragMark`),
`reorder.ts` (`Reorder`, slot previews, resolves `[data-tab-group]` rows),
`tab-drag.svelte.ts` (Essentials/split), `TabList.svelte` drop handlers.

Group DnD implemented:
- Tab → group header: `join: (id, group) => tabGroupAdd([id], group)` plus the
  `drop` early-return for `over.closest("[data-tab-group]")`.
- Drop before a group member: `Reorder` passes `before = member id` →
  `tabGroupAdd`/`SetTabEssential(false, before)` → `move_tab_beside` joins the
  group at that member; drop before a group root header → tab lands before the
  group / leaves its group.
- Whole-group header drag with placeholder ordering (`move_group_before`).

Compared with the 11-state list in the specification:
implemented implicitly: `Pressed` (pointerdown), `DragArmed` (4 px threshold),
`DraggingInStrip`, `HoveringGroup`/`HoveringInsertionPoint` (header hover and
slot preview), `Canceling` (Escape/blur) and completion on pointerup;
`DraggingDetached`, `AttachedToTarget`, `Committing` are **not** explicit
states (no cross-window detach, no temporary window). Not implemented:
drag auto-scroll at strip edges, hover-and-wait preview expansion of a
collapsed group, temporary collapse of an expanded group during header drag
(decision: no model mutation before release, so nothing to restore on Escape),
modifier multi-tab group drag, cross-window drag, drag cancellation tests
listed in §36.

## 9. Animation system

- CSS transitions/animations with design tokens; global reduced-motion switch
  in `frame/src/styles/axes/motion.css` (`prefers-reduced-motion` and
  `:root[data-reduce-motion="true"]`, durations collapse to 0.01 ms so events
  still fire). `GroupRow.svelte` lists its transitions in a reduced-motion
  block.
- No `BoundsAnimator` analogue. Collapse hides member rows immediately
  (`collapsedSidebarUnits`), so collapse/expand, group removal and drag
  reorder do not animate; hover/press transitions and the drag-lift card do.
- `frame/src/session/motion.svelte.ts` and
  `frame/src/session/sheet-spring.ts` exist for sheets/popups (not used for
  groups). `frame/src/styles/axes/` holds bootstrap/contrast/density/material/
  palette/tint/type/motion axes.

## 10. Microsoft Edge research and 25-scenario matrix

What was actually verified:
- Edge exists on this host: `C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe`,
  file version 159.0.4402.78 (read from file metadata).
- Official pages fetched: `explore.microsoft.com/en-us/edge/features/tab-groups`,
  `explore.microsoft.com/en-gb/edge/features/tab-groups`,
  `microsoft.com/en-us/edge/learning-center/how-to-organize-tabs`. Their
  returned text is marketing-level (custom names/colours, AI Organize tabs,
  vertical tabs, saved groups exist); no interaction details were available
  from them.
- No interactive Edge session was driven: the working rules forbid synthetic
  input / focus-stealing on live windows without the owner’s permission, and
  Edge’s internals are closed. Every Edge behaviour below is therefore an
  **assumption** mapped to the Chromium `main` sources named in the
  specification (which were read as reference: `tab_strip_model.h`,
  `tab_group.h`, `tab_group_visual_data.h`, `tab_group_color.h`,
  `tab_collection.h`, `tab_group_tab_collection.h`, `tab_strip_collection.h`,
  `tab_strip_model_observer.h`, `tab_strip.cc`, `tab_group_views.h`,
  `tab_group_header.cc`, `tab_group_editor_bubble_view.cc`,
  `tab_container.cc`).

| # | Scenario | Status on Zephium branch | Edge |
|---|---|---|---|
| 1 | Group from one tab | tab menu “Add Tab to New Group” → `AddToNewGroup`; tested in shell/core | assumption (Chromium `AddToNewGroup`) |
| 2 | Group from several tabs | selection bar button / `AddToNewGroup(ids)` in sidebar order, merges whole groups; tested | assumption |
| 3 | Add tab to group | menu submenu, drag on header / before member; tested | assumption |
| 4 | Rename | inline editor → `set_group_visuals` trim/clean; tested | assumption |
| 5 | Change colour | inline editor 9 swatches, clamp; tested | assumption |
| 6 | Collapse | header click → `collapsed: true`; rows hidden; tested (model + sidebar model) | assumption |
| 7 | Expand | header click; also auto-expand on activate/new tab; tested | assumption |
| 8 | Move within group | drop before a member → `move_tab_beside`; tested | assumption |
| 9 | Move between groups | drag to other header/member; tested | assumption |
| 10 | Extract tab | “Remove from Group” / drop before root; tested | assumption |
| 11 | Ungroup | `Ungroup` keeps tabs open in order, deletes group; tested | assumption |
| 12 | Move whole group | header drag → `move_group_before`; tested | assumption |
| 13 | Detach group to new window | **blocked**: Zephium has no multi-main-window architecture (§4) | not applicable |
| 14 | Move group to existing window | **blocked**: same | not applicable |
| 15 | Cancel DnD | Escape/blur cancels header drag; tab drag cancels via listeners; **no revert tests** (no model mutation until commit) | assumption |
| 16 | New tab inside group | header `+` / editor “New tab” → `NewTabInGroup` at end, expands collapsed group; tested | assumption |
| 17 | Close group | editor “Close group” → closes members through `Shell::close`, group removed; tested | assumption |
| 18 | Restore closed group | **not implemented** (Zephium `recently_closed` stores single tabs; no group restore record) | assumption |
| 19 | Pin saved group | **not implemented** (no Saved Groups) | assumption |
| 20 | Browser restart | core session round-trip tested; live restart with groups **not yet verified** | assumption |
| 21 | Vertical tabs | sidebar is the only tab presentation; groups render in it; tested via component/model tests, not live | n/a |
| 22 | Multi-selection | Ctrl/Shift selection + selection-bar grouping; component tests only | assumption |
| 23 | Pinned tabs | groups refuse pinned/Essentials; pinning extracts and prunes empty group; tested in core | assumption |
| 24 | Move collapsed group | header drag works regardless of collapse (no temporary expand/collapse); tested only at model level | assumption |
| 25 | Multiple windows simultaneously | **blocked**: single main window | not applicable |

## 11. Chromium → Zephium mapping (reused concepts, real implementations)

| Chromium concept (reference) | Zephium component |
|---|---|
| `TabGroupColorId` (0..8, persisted) | `TAB_GROUP_COLOR_COUNT`/`GroupState.color`; `frame/.../group-colors.ts` palette in same order |
| `TabGroupVisualData { title, color, is_collapsed }` | `GroupState`; `PersistedKind::Group`; `SidebarNodeKindView::Group` |
| `TabStripModel::{AddToNewGroup, AddToExistingGroup, RemoveFromGroup, MoveGroupTo, MoveWebContentsAt+EnsureGroupContiguity, CloseAllTabsInGroup, SetTabPinned}` | `Items::{add_to_new_group, add_to_existing_group(_at_end), remove_from_group, move_group_before, move_tab_beside, ungroup, set_group_visuals}` + `Shell::{operation_*, close}` |
| `TabGroupTabCollection` / `TabStripCollection` | `Items` tree: group node + `children` map; `roots` per `Placement` |
| `TabGroupEditorBubbleView` | `GroupRow.svelte` inline editor (no second popup stack — inline within the row) |
| `TabGroupHeader` (click collapse, right-click edit, drag) | `GroupRow.svelte` + `group-drag.svelte.ts` |
| `TabGroupUnderline` / `TabGroupHighlight` / `Drag Underline` | not implemented (sidebar rows; insertion marker `[data-group-drop]` only) |
| `TabStripModelObserver` notifications (`OnTabGroupChanged`, `TabGroupedStateChanged`) | projection recomputation after each shell `commit`; frame derives from `sidebarNodes()` (no event bus added) |
| `TabDragController` / `DraggingTabsSession` / `TabDragContext` | `RowDrag`, `Reorder`, `group-drag` (existing frame session primitives) |
| `BoundsAnimator` / `TabContainer` layout | CSS transitions + tokens; no strip animator exists |
| `TabRestoreService` closed groups | not implemented; Zephium `recently_closed` (single tabs) only |
| `SavedTabGroupService` / `TabGroupSyncService` | not implemented |

## 12. Existing APIs, reusable classes, required changes

Existing (before this branch) that were reused: `Items` tree with container
parents (`Folder`), `ItemId` ULIDs, `Items::insert` validation, `Shell::close`,
`Shell::operation_activate`, `tab_list` projection (`shell/projections.rs`),
`Shell::commit`, session `snapshot`/`restore` pipeline and store
admissibility, frame `RowDrag`/`Reorder`/`TabRow`/`TabList`/`SpacePeek`/
`TabSelectionBar`, `settle`/`bindings.ts` IPC pattern, `menu_text::label`
translation test, `DragMark`.

Changes introduced (all existing unless marked **NEW**):

- **NEW** `crates/zephium-core/src/groups.rs` (681) — group operations + tests.
- **NEW** `crates/zephium-app/src/shell/groups.rs` (160) — shell handlers.
- **NEW** `crates/zephium-app/src/shell/tests/groups.rs` (420) — 9 shell tests.
- **NEW** `frame/src/features/tabs/components/GroupRow.svelte` (480).
- **NEW** `frame/src/features/tabs/lib/group-colors.ts` (32).
- **NEW** `frame/src/session/group-drag.svelte.ts` (48).
- **NEW** `docs/native-tab-groups.md` (169), **NEW** this file.
- Modified: `crates/zephium-core/src/{item.rs, items.rs, lib.rs, session.rs}`,
  `crates/zephium-app/src/{api.rs, actor/mod.rs,
  shell/{mod.rs, operations.rs, scope.rs, projections.rs,
  extension_browser_surface.rs, tests/mod.rs, tests/view_lifecycle.rs}}`,
  `crates/zephium-ipc/src/lib.rs`,
  `crates/zephium-store/src/{actor.rs, hub/compatibility.rs}`,
  `desktop/src/lib.rs`, `desktop/src/menu_text.rs` (labels),
  `frame/messages/{en,ru}.json`,
  `frame/src/domain/tabs/tabs.svelte.ts`,
  `frame/src/features/tabs/components/{TabList.svelte, TabRow.svelte,
  SpacePeek.svelte, TabSelectionBar.svelte}`,
  `frame/src/features/tabs/lib/sidebar-model.ts`,
  `frame/src/features/tabs/tests/sidebar-model.test.ts`,
  `frame/src/session/{reorder.ts, row-drag.svelte.ts}`,
  `frame/src/shared/ipc/bindings.ts`.

## 13. Proposed/observed integration architecture and dependency graph

```
frame (Svelte 5)
  GroupRow / TabList / TabSelectionBar / TabRow / SpacePeek
      │ commands.tabGroup* / tabsSetEssential  (bindings.ts)
      ▼
desktop (Tauri commands, native menus, mini windows)
      │ Command::{AddToNewGroup, …, NewTabInGroup, CloseGroup}
      ▼
zephium-app Shell (shell/groups.rs, operations.rs, scope.rs)
      │ one mutation + one commit
      ▼
zephium-core Items tree (item.rs, items.rs, groups.rs)
      │ snapshot / restore
      ▼
zephium-store (actor admissibility, hub/session.rs meta.sqlite, legacy refusal)
```

Projection path (downwards): `shell/projections.rs` →
`zephium-ipc::SidebarNodeKindView` → `frame sidebar-model.ts` →
`TabList`/`GroupRow`. Session path: `shell/persistence.rs` → `store.save_session`
→ `meta.sqlite`; load in `shell/bootstrap.rs` → `session::restore`.

## 14. Conflicts and compatibility

- `Folder` serialisation unchanged; `PersistedKind::Group` is additive with
  serde defaults; legacy v1 writer refuses groups.
- `Items::insert` now rejects parented groups and non-Today groups — existing
  fixtures that only use folders/tabs are unaffected (core 559 tests pass).
- `SetTabEssential` with `essential: false` now permits `before` pointing to a
  group node or member; non-group behaviour unchanged.
- Context menu: `TabMenuTarget`/`TabMenuArmed` became structs (id, capture,
  group_color); desktop test updated.
- Colour enum order is persisted and frozen.
- No parallel tab/group state: the frame holds only derived view state
  (drag ghost, inline editor); the authoritative model stays in `Items`.

## 15. Test plan and current status

| Area | Where | Status |
|---|---|---|
| Core group ops (create, merge groups, add/remove/ungroup, visuals, move, at-end, empty pruning, `move_tab_beside` join/extract, insert refusal) | `crates/zephium-core/src/groups.rs` | 13 tests pass |
| Core lib | `zephium-core --lib` | 559 pass |
| Session group restore (round trip, no duplicates, clamp, flatten, refusal) | `crates/zephium-core/src/session.rs` | 4 tests pass |
| Shell group ops + scope rejections + drop join/extract + new tab/close/expand on activate + move whole group | `crates/zephium-app/src/shell/tests/groups.rs` | 9 tests pass |
| App lib | `zephium-app --lib` | 949 pass |
| Desktop (commands, menus, translations) | `zephium-desktop --lib` | 469 pass, 0 fail, 3 ignored (re-run after session-restore hardening) |
| Clippy `-D warnings` core+app | `cargo-msvc.cmd clippy -p zephium-core -p zephium-app -- -D warnings` | clean |
| Frame checks | `pnpm run typecheck`, eslint `--max-warnings 0`, stylelint, prettier | clean (latest after selection bar) |
| Frame tests | vitest unit `sidebar-model` (6), component `TabSelection` (24) | pass |
| Isolated live build/start | dev-identifier debug build (`app.zephium.dev`) | process alive, `MainWindowTitle = Zephium`, `msedgewebview2` children, isolated profile created, closed via `CloseMainWindow`; owner `app.zephium` untouched |
| Group flow in real window (create/drag/restart) | manual interaction | **not performed** |
| Release install | `tauri build --bundles nsis` | **not performed**; installed product is plugin-era build |

## 16. Risks and open gaps

1. **No multi-window** (§4): detach/move between windows (TZ 13/14/25/32/33) is
   blocked by Zephium’s single-main-window design and cannot be delivered
   without new browser-window architecture.
2. **No Saved Groups / closed-group restore** (TZ 18/19/48/52–56): no storage
   or UI; `recently_closed` only stores tabs.
3. **Editor not auto-opened** after creating a group from the tab menu
   (TZ 14.1 step 3).
4. **No group underline/highlight/drag-underline visuals** (TZ 12); sidebar
   rows only have the colour pill and insertion marker.
5. **Animations**: collapse/expand/removal/reorder are instant; no strip
   animation engine (TZ Part VIII).
6. **DnD gaps**: no auto-scroll, no hover preview expansion for collapsed
   groups, no revert test suite, explicit drag-state machine not formalised,
   no cross-window drag, no temporarily-collapsed header drag.
7. **Session live verification**: model round-trip is tested; actual restart
   with a group in the real profile is untested. Debug profile produced no
   `zephium.log` in `%APPDATA%/app.zephium.dev`.
8. **Stress/perf** (200 tabs / 30+ groups), accessibility audit, RTL/high-DPI
   checks, light/dark theme visual pass through the real webview: not done.
9. **Edge behavior verification**: no live matrix; assumptions are mapped to
   Chromium `main` sources only.
10. **Release build/install** not rebuilt for native branch.
