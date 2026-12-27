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
- [ ] Core operations: create group from tabs, add/remove tab, ungroup, close
      group, move group, collapse/expand, rename/recolour (atomic, contiguous
      children under the group node).
- [ ] Sidebar UI: `GroupRow.svelte` header (pill, colour dot, chevron, rename,
      colour menu), member indentation, collapse hides children only.
- [ ] Drag & drop: drag a tab into/out of a group node, drag a whole group
      header (with Escape cancel), insert preview.
- [ ] Session restore tests and interaction tests.
- [ ] Retire the old sidebar overlay approach.

## Compatibility

- Existing folders and tabs are untouched: `Folder` serialization is unchanged.
- `PersistedKind::Group` is additive; unknown variants would fail only in the
  legacy compatibility writer, which returns a structured error.
- Palette values come from Chromium's `TabGroupColorId` and must never be
  renumbered.
