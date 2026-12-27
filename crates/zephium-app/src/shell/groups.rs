//! Native tab group operations over the item tree.
//!
//! Each command maps to one atomic `Items` mutation (`zephium_core::groups`)
//! followed by a single commit, so observers see only the final state: a new
//! group with its tabs already contiguous, a dissolved group with its tabs
//! back in place, or updated visual data.

use super::*;

impl Shell {
    pub(super) fn operation_add_to_new_group(
        &mut self,
        tabs: Vec<ItemId>,
        color: u8,
    ) -> OperationDisposition {
        if tabs.is_empty() || tabs.iter().any(|id| !self.item_in_focused_scope(*id)) {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidScope);
        }
        if self.items.add_to_new_group(&tabs, color).is_none() {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        }
        mutation_result(self.commit(Vec::new()))
    }

    pub(super) fn operation_add_to_existing_group(
        &mut self,
        tabs: Vec<ItemId>,
        group: ItemId,
    ) -> OperationDisposition {
        if tabs.is_empty()
            || !self.group_in_focused_scope(group)
            || tabs.iter().any(|id| !self.item_in_focused_scope(*id))
        {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidScope);
        }
        if !self.items.add_to_existing_group(&tabs, group) {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        }
        mutation_result(self.commit(Vec::new()))
    }

    pub(super) fn operation_remove_from_group(
        &mut self,
        tabs: Vec<ItemId>,
    ) -> OperationDisposition {
        if tabs.is_empty() || tabs.iter().any(|id| !self.item_in_focused_scope(*id)) {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidScope);
        }
        if !self.items.remove_from_group(&tabs) {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        }
        mutation_result(self.commit(Vec::new()))
    }

    pub(super) fn operation_ungroup(&mut self, group: ItemId) -> OperationDisposition {
        if !self.group_in_focused_scope(group) {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidScope);
        }
        if !self.items.ungroup(group) {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        }
        mutation_result(self.commit(Vec::new()))
    }

    pub(super) fn operation_set_tab_group_visuals(
        &mut self,
        group: ItemId,
        title: Option<String>,
        color: Option<u8>,
        collapsed: Option<bool>,
    ) -> OperationDisposition {
        if !self.group_in_focused_scope(group) {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidScope);
        }
        if !self
            .items
            .set_group_visuals(group, title.map(Some), color, collapsed)
        {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        }
        mutation_result(self.commit(Vec::new()))
    }

    pub(super) fn operation_move_group_to(
        &mut self,
        group: ItemId,
        before: Option<ItemId>,
    ) -> OperationDisposition {
        if !self.group_in_focused_scope(group)
            || before.is_some_and(|before| {
                !self.item_in_focused_scope(before) && !self.group_in_focused_scope(before)
            })
        {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidScope);
        }
        if !self.items.move_group_before(group, before) {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        }
        mutation_result(self.commit(Vec::new()))
    }

    pub(super) fn operation_new_tab_in_group(&mut self, group: ItemId) -> OperationDisposition {
        if !self.group_in_focused_scope(group) {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidScope);
        }
        let Some((id, effects)) = self.open_new_tab_with_id() else {
            return operation_result(
                OperationOutcome::Rejected,
                OperationReason::ItemLimitReached,
            );
        };
        if !self.items.add_to_existing_group_at_end(&[id], group) {
            // The freshly minted tab never reached a view; drop it cleanly.
            let _ = self.items.remove(id);
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        }
        // Edge expands a collapsed group when a tab is opened inside it so the
        // new active page is never hidden behind the header.
        self.expand_group(group);
        mutation_result(self.commit(effects))
    }

    pub(super) fn operation_close_group(&mut self, group: ItemId) -> OperationDisposition {
        if !self.group_in_focused_scope(group) {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidScope);
        }
        let tabs: Vec<ItemId> = self.items.children(group).to_vec();
        if tabs.is_empty() {
            return operation_result(OperationOutcome::NoOp, OperationReason::StateUnchanged);
        }
        // Ordinary close per tab: the closed-tab history records each one and
        // the group disappears with its last member.
        let mut native = NativeWork::default();
        for id in tabs {
            native.merge(self.close(id));
        }
        mutation_result(native)
    }

    /// Expands `group` when it is collapsed; no-op otherwise.
    fn expand_group(&mut self, group: ItemId) {
        let collapsed = matches!(
            self.items.get(group).map(|item| &item.kind),
            Some(zephium_core::item::ItemKind::Group(state)) if state.collapsed
        );
        if collapsed {
            let _ = self.items.set_group_visuals(group, None, None, Some(false));
        }
    }

    /// Chromium keeps `is_collapsed` untouched when a hidden member is
    /// activated programmatically; Edge expands the group so the active page is
    /// never invisible. We follow Edge and expand the parent group.
    pub(super) fn expand_group_of_tab(&mut self, tab: ItemId) {
        let Some(parent) = self.items.get(tab).and_then(|item| item.parent) else {
            return;
        };
        self.expand_group(parent);
    }
}
