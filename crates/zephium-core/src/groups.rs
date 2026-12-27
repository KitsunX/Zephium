//! Native tab groups over the item tree.
//!
//! A group is a container item (`ItemKind::Group`) in a space's Today section;
//! its children are the member tabs. Membership is therefore the tree itself —
//! there is no parallel group table — and the group's tabs are contiguous by
//! construction. The operations mirror Chromium's `TabStripModel` group API:
//! `AddToNewGroup`, `AddToExistingGroup`, `RemoveFromGroup`, ungroup,
//! `MoveGroupTo`, visual-data changes for title/colour/collapsed.
//!
//! Pinned and Essentials tabs never join a group (§51 of the spec): tabs in
//! any placement other than `Space { section: Today }` are refused.

use std::collections::{HashMap, HashSet};

use crate::ids::ItemId;
use crate::item::{GroupState, Item, ItemKind, Placement, SpaceSection, TAB_GROUP_COLOR_COUNT};
use crate::items::Items;

fn in_today(placement: Placement) -> bool {
    matches!(
        placement,
        Placement::Space {
            section: SpaceSection::Today,
            ..
        }
    )
}

/// Same limits as folder names: no control or bidi-override characters and
/// at most `MAX_SESSION_NAME_CHARS`, so a stored session stays admissible.
fn clean_group_title(value: &str) -> String {
    value
        .chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(
                    *c,
                    '\u{061c}'
                        | '\u{200e}'
                        | '\u{200f}'
                        | '\u{202a}'..='\u{202e}'
                        | '\u{2066}'..='\u{2069}'
                )
        })
        .take(crate::session::MAX_SESSION_NAME_CHARS)
        .collect::<String>()
        .trim()
        .to_owned()
}

impl Items {
    /// Depth-first sidebar order of every node under `placement`.
    fn order_map(&self, placement: Placement) -> HashMap<ItemId, usize> {
        fn walk(items: &Items, id: ItemId, next: &mut usize, order: &mut HashMap<ItemId, usize>) {
            order.insert(id, *next);
            *next += 1;
            for &child in items.children(id) {
                walk(items, child, next, order);
            }
        }
        let mut order = HashMap::new();
        let mut next = 0;
        for &root in self.roots.get(&placement).map(Vec::as_slice).unwrap_or(&[]) {
            walk(self, root, &mut next, &mut order);
        }
        order
    }

    /// The root slot of `id` in `placement`'s roots list, when present.
    fn root_index(&self, placement: Placement, id: ItemId) -> Option<usize> {
        self.roots
            .get(&placement)?
            .iter()
            .position(|candidate| *candidate == id)
    }

    /// Chromium `AddToNewGroup`: reorders the chosen tabs into one contiguous
    /// block wrapped in a new group, inserted where the first of them already
    /// sits. Tabs are taken in their current sidebar order, not the caller's
    /// order. A group that is only partly selected is merged whole instead of
    /// being split in half. Refuses anything outside the Today section.
    pub fn add_to_new_group(&mut self, tabs: &[ItemId], color: u8) -> Option<ItemId> {
        let mut chosen: HashSet<ItemId> = tabs.iter().copied().collect();
        chosen.retain(|id| self.get(*id).is_some_and(|item| item.tab().is_some()));
        let first = *chosen.iter().next()?;
        let placement = self.get(first)?.placement;
        if !in_today(placement) {
            return None;
        }
        if !chosen.iter().all(|id| {
            self.get(*id)
                .is_some_and(|item| item.placement == placement)
        }) {
            return None;
        }

        // A selected tab inside a group pulls the whole group in: a group is
        // never split in half. Tabs inside folders are refused instead of
        // silently extracting folder content.
        let mut merged_groups: Vec<ItemId> = Vec::new();
        for id in tabs {
            let Some(item) = self.get(*id) else { continue };
            let Some(parent) = item.parent else { continue };
            match self.get(parent).map(|item| &item.kind) {
                Some(ItemKind::Group(_)) => {
                    if !merged_groups.contains(&parent) {
                        merged_groups.push(parent);
                    }
                    for &child in self.children(parent) {
                        self.get(child).and_then(Item::tab)?;
                        chosen.insert(child);
                    }
                }
                _ => return None,
            }
        }

        // Sidebar order decides both membership order and insertion point.
        let roots = self.roots.get(&placement)?.clone();
        let mut ordered: Vec<ItemId> = Vec::new();
        let mut insert_at: Option<usize> = None;
        for (index, root) in roots.iter().enumerate() {
            if merged_groups.contains(root) {
                let children = self.children(*root);
                if children.is_empty() {
                    continue;
                }
                if insert_at.is_none() {
                    insert_at = Some(index);
                }
                ordered.extend(children.iter().copied());
            } else if self.get(*root).and_then(Item::tab).is_some() && chosen.contains(root) {
                if insert_at.is_none() {
                    insert_at = Some(index);
                }
                ordered.push(*root);
            } else if self.get(*root).and_then(Item::tab).is_some() && !chosen.contains(root) {
                continue;
            } else if let Some(ItemKind::Group(_)) = self.get(*root).map(|item| &item.kind) {
                // An unselected group: its children are not chosen (otherwise
                // the merge above already collected it).
            }
        }
        let insert_at = insert_at?;
        if ordered.is_empty() {
            return None;
        }

        let mut group_id = ItemId::generate();
        while self.get(group_id).is_some() {
            group_id = ItemId::generate();
        }

        // Detach the merged groups and the chosen tabs from their slots.
        let roots_len = {
            let roots = self.roots.get_mut(&placement)?;
            roots.retain(|root| !merged_groups.contains(root) && !chosen.contains(root));
            roots.len()
        };
        for group in &merged_groups {
            self.children.remove(group);
            self.items.remove(group);
        }
        for tab in &ordered {
            if let Some(item) = self.items.get_mut(tab) {
                item.parent = Some(group_id);
                item.placement = placement;
            }
        }
        let at = insert_at.min(roots_len);
        self.insert_in_roots(group_id, placement, at);

        self.children.insert(group_id, ordered);
        self.items.insert(
            group_id,
            Item {
                id: group_id,
                parent: None,
                placement,
                kind: ItemKind::Group(GroupState::new(color)),
            },
        );
        Some(group_id)
    }

    fn insert_in_roots(&mut self, id: ItemId, placement: Placement, index: usize) {
        let roots = self.roots.entry(placement).or_default();
        let index = index.min(roots.len());
        roots.insert(index, id);
    }

    /// Chromium `AddToExistingGroup`: `tabs` leave whatever container they were
    /// in and become children of `group`. Tabs that sat before the group are
    /// inserted at its start, tabs after it at its end, each preserving their
    /// sidebar order. A group that loses its last tab is removed.
    pub fn add_to_existing_group(&mut self, tabs: &[ItemId], group: ItemId) -> bool {
        self.move_into_group(tabs, group, false)
    }

    /// Chromium `AddToExistingGroup(..., add_to_end = true)`: every tab lands
    /// at the group's end regardless of the slot it came from. Used when a new
    /// tab is opened inside a group.
    pub fn add_to_existing_group_at_end(&mut self, tabs: &[ItemId], group: ItemId) -> bool {
        self.move_into_group(tabs, group, true)
    }

    fn move_into_group(&mut self, tabs: &[ItemId], group: ItemId, add_to_end: bool) -> bool {
        let Some(group_item) = self.get(group) else {
            return false;
        };
        if !matches!(group_item.kind, ItemKind::Group(_)) || group_item.parent.is_some() {
            return false;
        }
        let placement = group_item.placement;
        if !in_today(placement) {
            return false;
        }
        let Some(group_pos) = self.root_index(placement, group) else {
            return false;
        };
        let order = self.order_map(placement);
        let mut moving: Vec<ItemId> = Vec::new();
        for &id in tabs {
            let Some(item) = self.get(id) else { continue };
            if id == group || item.tab().is_none() || item.placement != placement {
                return false;
            }
            if matches!(
                self.get(item.parent.unwrap_or(id)).map(|i| &i.kind),
                Some(ItemKind::Folder { .. })
            ) && item.parent.is_some()
            {
                return false;
            }
            if !moving.contains(&id) {
                moving.push(id);
            }
        }
        if moving.is_empty() {
            return false;
        }
        moving.sort_by_key(|id| order.get(id).copied().unwrap_or(usize::MAX));
        // `group_pos` is the root index while `order` is a node index; compare
        // against the group's node position instead.
        let group_order = order.get(&group).copied().unwrap_or(group_pos);
        let (front, back): (Vec<ItemId>, Vec<ItemId>) = if add_to_end {
            (Vec::new(), moving.clone())
        } else {
            moving
                .iter()
                .copied()
                .partition(|id| order.get(id).copied().unwrap_or(usize::MAX) < group_order)
        };

        // Remove each tab from its current slot; drop emptied groups.
        for &tab in &moving {
            let Some(item) = self.get(tab) else { continue };
            match item.parent {
                Some(parent)
                    if matches!(self.get(parent).map(|i| &i.kind), Some(ItemKind::Group(_))) =>
                {
                    if let Some(list) = self.children.get_mut(&parent) {
                        list.retain(|id| *id != tab);
                    }
                    if self.children.get(&parent).is_none_or(Vec::is_empty) {
                        self.children.remove(&parent);
                        self.items.remove(&parent);
                        if let Some(roots) = self.roots.get_mut(&placement) {
                            roots.retain(|root| *root != parent);
                        }
                    }
                }
                _ => {
                    if let Some(roots) = self.roots.get_mut(&placement) {
                        roots.retain(|root| *root != tab);
                    }
                }
            }
        }
        // Re-resolve the group slot after removals may have shifted the roots.
        let children = self.children.entry(group).or_default();
        for tab in front.into_iter().rev() {
            children.insert(0, tab);
        }
        children.extend(back);
        for tab in moving {
            if let Some(item) = self.items.get_mut(&tab) {
                item.parent = Some(group);
                item.placement = placement;
            }
        }
        true
    }

    /// Chromium `RemoveFromGroup`: the tabs stay open and land directly after
    /// their group in the sidebar, preserving their order. A group that loses
    /// its last tab disappears and its tabs take its place.
    pub fn remove_from_group(&mut self, tabs: &[ItemId]) -> bool {
        let mut changed = false;
        let mut touched_groups: Vec<ItemId> = Vec::new();
        for &tab in tabs {
            let Some(item) = self.get(tab) else { continue };
            let Some(parent) = item.parent else { continue };
            if !matches!(self.get(parent).map(|i| &i.kind), Some(ItemKind::Group(_))) {
                continue;
            }
            if !touched_groups.contains(&parent) {
                touched_groups.push(parent);
            }
        }
        for group in touched_groups {
            let Some(placement) = self.get(group).map(|item| item.placement) else {
                continue;
            };
            let before = self.children.get(&group).cloned().unwrap_or_default();
            let leaving: HashSet<ItemId> = tabs
                .iter()
                .copied()
                .filter(|tab| self.get(*tab).and_then(|i| i.parent) == Some(group))
                .collect();
            if leaving.is_empty() {
                continue;
            }
            let keep: Vec<ItemId> = before
                .iter()
                .copied()
                .filter(|id| !leaving.contains(id))
                .collect();
            let gone: Vec<ItemId> = before
                .iter()
                .copied()
                .filter(|id| leaving.contains(id))
                .collect();
            let Some(position) = self.root_index(placement, group) else {
                continue;
            };
            for tab in &gone {
                if let Some(item) = self.items.get_mut(tab) {
                    item.parent = None;
                    item.placement = placement;
                }
            }
            if keep.is_empty() {
                // The empty group gives way to its tabs.
                self.children.remove(&group);
                self.items.remove(&group);
                let roots = self.roots.entry(placement).or_default();
                roots.remove(position);
                let at = position.min(roots.len());
                for (offset, tab) in gone.iter().enumerate() {
                    roots.insert((at + offset).min(roots.len()), *tab);
                }
            } else {
                self.children.insert(group, keep);
                let roots = self.roots.entry(placement).or_default();
                let at = (position + 1).min(roots.len());
                for (offset, tab) in gone.iter().enumerate() {
                    roots.insert((at + offset).min(roots.len()), *tab);
                }
            }
            changed = true;
        }
        changed
    }

    /// Ungroup: every tab stays open and takes the group's place, in order.
    pub fn ungroup(&mut self, group: ItemId) -> bool {
        let Some(item) = self.get(group) else {
            return false;
        };
        if !matches!(item.kind, ItemKind::Group(_)) || item.parent.is_some() {
            return false;
        }
        let placement = item.placement;
        let Some(position) = self.root_index(placement, group) else {
            return false;
        };
        let children = self.children.remove(&group).unwrap_or_default();
        self.items.remove(&group);
        for tab in &children {
            if let Some(item) = self.items.get_mut(tab) {
                item.parent = None;
                item.placement = placement;
            }
        }
        let roots = self.roots.entry(placement).or_default();
        roots.remove(position);
        let at = position.min(roots.len());
        for (offset, tab) in children.into_iter().enumerate() {
            roots.insert((at + offset).min(roots.len()), tab);
        }
        true
    }

    /// Chromium `ChangeTabGroupVisuals`: rename, recolour, collapse/expand.
    /// Colours clamp to the nine-value palette (grey fallback).
    pub fn set_group_visuals(
        &mut self,
        group: ItemId,
        title: Option<Option<String>>,
        color: Option<u8>,
        collapsed: Option<bool>,
    ) -> bool {
        let Some(item) = self.items.get_mut(&group) else {
            return false;
        };
        let ItemKind::Group(state) = &mut item.kind else {
            return false;
        };
        if let Some(title) = title {
            state.title = title
                .map(|title| clean_group_title(&title))
                .filter(|title| !title.is_empty());
        }
        if let Some(color) = color {
            state.color = color.min(TAB_GROUP_COLOR_COUNT - 1);
        }
        if let Some(collapsed) = collapsed {
            state.collapsed = collapsed;
        }
        true
    }

    /// Chromium `MoveGroupTo`: moves the whole group node within its
    /// container's sibling list. `before: None` appends to the end.
    pub fn move_group_before(&mut self, group: ItemId, before: Option<ItemId>) -> bool {
        let Some(item) = self.get(group) else {
            return false;
        };
        if !matches!(item.kind, ItemKind::Group(_)) || item.parent.is_some() {
            return false;
        }
        let placement = item.placement;
        if before == Some(group) {
            return self.root_index(placement, group).is_some();
        }
        if let Some(before) = before {
            if self
                .get(before)
                .is_none_or(|target| target.parent.is_some() || target.placement != placement)
            {
                return false;
            }
        }
        let Some(roots) = self.roots.get_mut(&placement) else {
            return false;
        };
        let Some(current) = roots.iter().position(|id| *id == group) else {
            return false;
        };
        roots.remove(current);
        let index = before
            .and_then(|before| roots.iter().position(|id| *id == before))
            .unwrap_or(roots.len());
        roots.insert(index, group);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::SpaceId;

    fn placement() -> Placement {
        Placement::Space {
            space: SpaceId::from(1_u128),
            section: SpaceSection::Today,
        }
    }

    fn tab(id: u128) -> ItemId {
        ItemId::from(id)
    }

    fn setup(ids: &[u128]) -> Items {
        let mut items = Items::default();
        for id in ids {
            assert!(items.insert_tab(tab(*id), placement()));
        }
        items
    }

    fn root_ids(items: &Items) -> Vec<ItemId> {
        items.roots(placement()).to_vec()
    }

    #[test]
    fn add_to_new_group_keeps_sidebar_order_and_contiguity() {
        let mut items = setup(&[1, 2, 3, 4]);
        let group = items
            .add_to_new_group(&[tab(4), tab(2)], 2)
            .expect("group created");
        assert_eq!(root_ids(&items), vec![tab(1), group, tab(3)]);
        assert_eq!(items.children(group), &[tab(2), tab(4)]);
        assert_eq!(items.get(tab(2)).unwrap().parent, Some(group));
        assert_eq!(items.get(tab(4)).unwrap().parent, Some(group));
        let Some(ItemKind::Group(state)) = items.get(group).map(|item| &item.kind) else {
            panic!("group kind");
        };
        assert_eq!(state.color, 2);
        assert!(!state.collapsed);
        assert_eq!(state.title, None);
    }

    #[test]
    fn add_to_new_group_merges_a_fully_selected_group_instead_of_splitting_it() {
        let mut items = setup(&[1, 2, 3, 4]);
        let first = items.add_to_new_group(&[tab(2), tab(3)], 1).unwrap();
        let second = items.add_to_new_group(&[tab(2), tab(4)], 4).unwrap();
        assert_ne!(first, second);
        assert!(items.get(first).is_none(), "the old group was merged away");
        assert_eq!(items.children(second), &[tab(2), tab(3), tab(4)]);
        assert_eq!(root_ids(&items), vec![tab(1), second]);
    }

    #[test]
    fn add_to_new_group_refuses_pinned_tabs() {
        let mut items = Items::default();
        let pinned = Placement::Space {
            space: SpaceId::from(1_u128),
            section: SpaceSection::Pinned,
        };
        let a = tab(10);
        let b = tab(11);
        assert!(items.insert_tab(a, pinned));
        assert!(items.insert_tab(b, pinned));
        assert!(items.add_to_new_group(&[a, b], 1).is_none());
        assert_eq!(items.roots(pinned), &[a, b]);
    }

    #[test]
    fn add_to_existing_group_places_before_and_after_tabs_around_the_block() {
        let mut items = setup(&[1, 2, 3, 4, 5]);
        let group = items.add_to_new_group(&[tab(2), tab(3)], 1).unwrap();
        assert!(items.add_to_existing_group(&[tab(5), tab(1)], group));
        assert_eq!(items.children(group), &[tab(1), tab(2), tab(3), tab(5)]);
        assert_eq!(root_ids(&items), vec![group, tab(4)]);
    }

    #[test]
    fn add_to_existing_group_empties_the_source_group_and_removes_it() {
        let mut items = setup(&[1, 2, 3]);
        let a = items.add_to_new_group(&[tab(1)], 1).unwrap();
        let b = items.add_to_new_group(&[tab(3)], 2).unwrap();
        assert!(items.add_to_existing_group(&[tab(3)], a));
        assert!(items.get(b).is_none(), "the emptied group is removed");
        assert_eq!(items.children(a), &[tab(1), tab(3)]);
        assert_eq!(root_ids(&items), vec![a, tab(2)]);
    }

    #[test]
    fn remove_from_group_keeps_tabs_open_after_the_group_and_cleans_empty_groups() {
        let mut items = setup(&[1, 2, 3, 4]);
        let group = items
            .add_to_new_group(&[tab(2), tab(3), tab(4)], 3)
            .unwrap();
        assert!(items.remove_from_group(&[tab(2), tab(4)]));
        assert_eq!(items.children(group), &[tab(3)]);
        assert_eq!(root_ids(&items), vec![tab(1), group, tab(2), tab(4)]);
        assert_eq!(items.get(tab(2)).unwrap().parent, None);

        assert!(items.remove_from_group(&[tab(3)]));
        assert!(items.get(group).is_none(), "an empty group is removed");
        assert_eq!(root_ids(&items), vec![tab(1), tab(3), tab(2), tab(4)]);
    }

    #[test]
    fn ungroup_restores_tabs_in_place_in_order() {
        let mut items = setup(&[1, 2, 3, 4]);
        let group = items.add_to_new_group(&[tab(2), tab(3)], 5).unwrap();
        assert!(items.ungroup(group));
        assert!(items.get(group).is_none());
        assert_eq!(root_ids(&items), vec![tab(1), tab(2), tab(3), tab(4)]);
        for id in [tab(2), tab(3)] {
            assert_eq!(items.get(id).unwrap().parent, None);
        }
        assert!(!items.ungroup(group), "ungrouping a gone group fails");
    }

    #[test]
    fn visuals_clamp_the_colour_and_trim_the_title() {
        let mut items = setup(&[1, 2]);
        let group = items.add_to_new_group(&[tab(1), tab(2)], 0).unwrap();
        assert!(items.set_group_visuals(group, Some(Some("  Work ".into())), Some(99), Some(true)));
        let Some(ItemKind::Group(state)) = items.get(group).map(|item| &item.kind) else {
            panic!("group kind");
        };
        assert_eq!(state.title.as_deref(), Some("Work"));
        assert_eq!(state.color, TAB_GROUP_COLOR_COUNT - 1);
        assert!(state.collapsed);
        // An empty title clears the custom name.
        assert!(items.set_group_visuals(group, Some(Some("   ".into())), None, None));
        let Some(ItemKind::Group(state)) = items.get(group).map(|item| &item.kind) else {
            panic!("group kind");
        };
        assert_eq!(state.title, None);
    }

    #[test]
    fn add_to_existing_group_at_end_appends_whatever_the_source_slot() {
        let mut items = setup(&[1, 2, 3, 4]);
        let group = items.add_to_new_group(&[tab(3), tab(4)], 1).unwrap();
        // tab(1) sits before the group; the default path puts it at the front,
        // the add_to_end path must still append it.
        assert!(items.add_to_existing_group(&[tab(1)], group));
        assert_eq!(items.children(group), &[tab(1), tab(3), tab(4)]);
        assert!(items.add_to_existing_group_at_end(&[tab(2)], group));
        assert_eq!(items.children(group), &[tab(1), tab(3), tab(4), tab(2)]);
        assert_eq!(root_ids(&items), vec![group]);
    }

    #[test]
    fn removing_the_last_tab_of_a_group_drops_the_group_root() {
        let mut items = setup(&[1, 2, 3]);
        let group = items.add_to_new_group(&[tab(1), tab(2)], 2).unwrap();
        assert_eq!(root_ids(&items), vec![group, tab(3)]);
        let _ = items.remove(tab(1));
        assert!(items.get(group).is_some(), "a group with one tab stays");
        assert_eq!(items.children(group), &[tab(2)]);
        let _ = items.remove(tab(2));
        assert!(items.get(group).is_none(), "the empty group is dropped");
        assert_eq!(root_ids(&items), vec![tab(3)]);
        assert!(!items.children.contains_key(&group));
    }

    #[test]
    fn move_tab_beside_joins_groups_at_the_drop_point_and_extracts_outside() {
        let mut items = setup(&[1, 2, 3, 4, 5]);
        let group = items.add_to_new_group(&[tab(3), tab(4)], 1).unwrap();
        // Root tab dropped before a member joins that group at the member's slot.
        assert!(items.move_tab_beside(tab(1), placement(), Some(tab(4))));
        assert_eq!(root_ids(&items), vec![tab(2), group, tab(5)]);
        assert_eq!(items.children(group), &[tab(3), tab(1), tab(4)]);
        // A member dropped before a root tab leaves its group.
        assert!(items.move_tab_beside(tab(1), placement(), Some(tab(2))));
        assert_eq!(items.get(tab(1)).unwrap().parent, None);
        assert_eq!(items.children(group), &[tab(3), tab(4)]);
        assert_eq!(root_ids(&items), vec![tab(1), tab(2), group, tab(5)]);
        // Reordering inside the same group keeps every other member.
        assert!(items.move_tab_beside(tab(4), placement(), Some(tab(3))));
        assert_eq!(items.children(group), &[tab(4), tab(3)]);
        // Dropping before a group node stays at root, before the group.
        assert!(items.move_tab_beside(tab(2), placement(), Some(group)));
        assert_eq!(root_ids(&items), vec![tab(1), tab(2), group, tab(5)]);
        // Extracting the only member drops its now-empty group.
        let solo = items.add_to_new_group(&[tab(5)], 2).unwrap();
        assert!(items.move_tab_beside(tab(5), placement(), None));
        assert!(items.get(solo).is_none());
        assert_eq!(root_ids(&items), vec![tab(1), tab(2), group, tab(5)]);
    }

    #[test]
    fn move_tab_to_root_prunes_the_group_it_emptied() {
        let mut items = setup(&[1, 2]);
        let group = items.add_to_new_group(&[tab(1)], 1).unwrap();
        assert!(items.move_tab_to_root(
            tab(1),
            Placement::Favorites {
                space: SpaceId::from(1),
            },
            None,
        ));
        assert!(items.get(group).is_none());
        assert_eq!(items.get(tab(1)).unwrap().parent, None);
    }

    #[test]
    fn move_group_before_reorders_whole_groups_only() {
        let mut items = setup(&[1, 2, 3, 4, 5]);
        let a = items.add_to_new_group(&[tab(1), tab(2)], 1).unwrap();
        let b = items.add_to_new_group(&[tab(4), tab(5)], 2).unwrap();
        assert!(items.move_group_before(a, Some(b)));
        assert_eq!(root_ids(&items), vec![tab(3), a, b]);
        assert_eq!(items.children(a), &[tab(1), tab(2)]);
        assert_eq!(items.children(b), &[tab(4), tab(5)]);
        assert!(items.move_group_before(a, None));
        assert_eq!(root_ids(&items), vec![tab(3), b, a]);
        assert!(!items.move_group_before(tab(3), None));
    }
}
