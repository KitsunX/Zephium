use super::*;
use zephium_ipc::SidebarNodeKindView;

fn three_tabs() -> (Shell, Screen, Vec<ItemId>) {
    let (mut shell, _engine, screen) = setup();
    shell.handle(Command::Bootstrap);
    let first = active_id(&screen);
    shell.handle(Command::Open);
    let second = active_id(&screen);
    shell.handle(Command::Open);
    let third = active_id(&screen);
    (shell, screen, vec![first, second, third])
}

fn projected_group(state: &ItemsState) -> (String, Option<String>, u8, bool) {
    state
        .nodes
        .iter()
        .find_map(|node| match &node.kind {
            SidebarNodeKindView::Group {
                title,
                color,
                collapsed,
            } => Some((node.id.clone(), title.clone(), *color, *collapsed)),
            _ => None,
        })
        .expect("a group node is projected")
}

#[test]
fn add_to_new_group_wraps_selected_tabs_into_a_projectable_group() {
    let (mut shell, screen, tabs) = three_tabs();
    let disposition = shell.handle_operation(Command::AddToNewGroup {
        tabs: vec![tabs[2], tabs[1]],
        color: 3,
    });
    assert_ne!(disposition.outcome, OperationOutcome::Rejected);

    let state = last(&screen);
    let (group_id, title, color, collapsed) = projected_group(&state);
    assert_eq!(title, None);
    assert_eq!(color, 3);
    assert!(!collapsed);

    let group = ItemId::parse(&group_id).unwrap();
    assert_eq!(shell.items.children(group), &[tabs[1], tabs[2]]);
    assert_eq!(shell.items.get(tabs[1]).unwrap().parent, Some(group));
    assert_eq!(shell.items.get(tabs[0]).unwrap().parent, None);

    // The projection walks group children right after the group node, in
    // sidebar order, and the group is a root-level node.
    let group_node = state
        .nodes
        .iter()
        .position(|node| node.id == group_id)
        .unwrap();
    assert_eq!(state.nodes[group_node].parent_id, None);
    let children: Vec<String> = state
        .nodes
        .iter()
        .filter(|node| node.parent_id.as_deref() == Some(group_id.as_str()))
        .map(|node| node.id.clone())
        .collect();
    assert_eq!(children, vec![tabs[1].to_string(), tabs[2].to_string()]);
}

#[test]
fn set_tab_group_visuals_renames_recolours_and_collapses_then_clears_the_title() {
    let (mut shell, screen, tabs) = three_tabs();
    assert_ne!(
        shell
            .handle_operation(Command::AddToNewGroup {
                tabs: vec![tabs[0], tabs[1]],
                color: 1,
            })
            .outcome,
        OperationOutcome::Rejected
    );
    let (group_id, ..) = projected_group(&last(&screen));
    let group = ItemId::parse(&group_id).unwrap();

    assert_ne!(
        shell
            .handle_operation(Command::SetTabGroupVisuals {
                group,
                title: Some("  Work \u{202e} ".into()),
                color: Some(99),
                collapsed: Some(true),
            })
            .outcome,
        OperationOutcome::Rejected
    );
    let (_, title, color, collapsed) = projected_group(&last(&screen));
    assert_eq!(title.as_deref(), Some("Work"));
    assert_eq!(color, 8, "an out-of-range colour clamps to the palette top");
    assert!(collapsed);

    assert_ne!(
        shell
            .handle_operation(Command::SetTabGroupVisuals {
                group,
                title: Some("   ".into()),
                color: None,
                collapsed: Some(false),
            })
            .outcome,
        OperationOutcome::Rejected
    );
    let (_, title, _, collapsed) = projected_group(&last(&screen));
    assert_eq!(title, None, "an empty title clears the custom name");
    assert!(!collapsed);
}

#[test]
fn add_remove_and_ungroup_keep_tabs_open_and_remove_empty_groups() {
    let (mut shell, screen, tabs) = three_tabs();
    assert_ne!(
        shell
            .handle_operation(Command::AddToNewGroup {
                tabs: vec![tabs[1], tabs[2]],
                color: 2,
            })
            .outcome,
        OperationOutcome::Rejected
    );
    let (group_id, ..) = projected_group(&last(&screen));
    let group = ItemId::parse(&group_id).unwrap();

    // Adding another tab moves it in; the tab stays alive.
    assert_ne!(
        shell
            .handle_operation(Command::AddToExistingGroup {
                tabs: vec![tabs[0]],
                group,
            })
            .outcome,
        OperationOutcome::Rejected
    );
    assert_eq!(shell.items.children(group), &[tabs[0], tabs[1], tabs[2]]);
    assert!(shell.items.get(tabs[0]).is_some());

    // Removing two leaves the group with one tab and puts them after it.
    assert_ne!(
        shell
            .handle_operation(Command::RemoveFromGroup {
                tabs: vec![tabs[0], tabs[2]],
            })
            .outcome,
        OperationOutcome::Rejected
    );
    assert_eq!(shell.items.children(group), &[tabs[1]]);
    assert_eq!(shell.items.get(tabs[0]).unwrap().parent, None);

    // Ungrouping the last member dissolves the group; the tab stays open.
    assert_ne!(
        shell.handle_operation(Command::Ungroup { group }).outcome,
        OperationOutcome::Rejected
    );
    assert!(shell.items.get(group).is_none());
    assert_eq!(shell.items.get(tabs[1]).unwrap().parent, None);
    assert!(shell.items.get(tabs[1]).is_some());

    let state = last(&screen);
    assert!(
        !state
            .nodes
            .iter()
            .any(|node| matches!(node.kind, SidebarNodeKindView::Group { .. })),
        "no group node remains projected"
    );
}

#[test]
fn new_tab_in_group_appends_to_the_group_and_expands_it() {
    let (mut shell, screen, tabs) = three_tabs();
    assert_ne!(
        shell
            .handle_operation(Command::AddToNewGroup {
                tabs: vec![tabs[0], tabs[1]],
                color: 1,
            })
            .outcome,
        OperationOutcome::Rejected
    );
    let (group_id, ..) = projected_group(&last(&screen));
    let group = ItemId::parse(&group_id).unwrap();
    assert_ne!(
        shell
            .handle_operation(Command::SetTabGroupVisuals {
                group,
                title: None,
                color: None,
                collapsed: Some(true),
            })
            .outcome,
        OperationOutcome::Rejected
    );
    assert_ne!(
        shell
            .handle_operation(Command::NewTabInGroup { group })
            .outcome,
        OperationOutcome::Rejected
    );
    let children = shell.items.children(group).to_vec();
    assert_eq!(children.len(), 3);
    let new_tab = *children.last().unwrap();
    assert_eq!(active_id(&screen), new_tab);
    let (_, _, _, collapsed) = projected_group(&last(&screen));
    assert!(!collapsed, "the group expands so the new tab is visible");
}

#[test]
fn close_group_closes_its_tabs_and_removes_the_empty_group() {
    let (mut shell, screen, tabs) = three_tabs();
    assert_ne!(
        shell
            .handle_operation(Command::AddToNewGroup {
                tabs: vec![tabs[1], tabs[2]],
                color: 2,
            })
            .outcome,
        OperationOutcome::Rejected
    );
    let (group_id, ..) = projected_group(&last(&screen));
    let group = ItemId::parse(&group_id).unwrap();
    assert_ne!(
        shell
            .handle_operation(Command::CloseGroup { group })
            .outcome,
        OperationOutcome::Rejected
    );
    assert!(shell.items.get(group).is_none());
    assert!(shell.items.get(tabs[1]).is_none());
    assert!(shell.items.get(tabs[2]).is_none());
    assert!(shell.items.get(tabs[0]).is_some());
    assert_eq!(active_id(&screen), tabs[0]);
}

#[test]
fn activating_a_tab_inside_a_collapsed_group_expands_the_group() {
    let (mut shell, screen, tabs) = three_tabs();
    assert_ne!(
        shell
            .handle_operation(Command::AddToNewGroup {
                tabs: vec![tabs[1], tabs[2]],
                color: 4,
            })
            .outcome,
        OperationOutcome::Rejected
    );
    let (group_id, ..) = projected_group(&last(&screen));
    let group = ItemId::parse(&group_id).unwrap();
    assert_ne!(
        shell
            .handle_operation(Command::SetTabGroupVisuals {
                group,
                title: None,
                color: None,
                collapsed: Some(true),
            })
            .outcome,
        OperationOutcome::Rejected
    );
    assert_ne!(
        shell.handle_operation(Command::Activate(tabs[1])).outcome,
        OperationOutcome::Rejected
    );
    let (_, _, _, collapsed) = projected_group(&last(&screen));
    assert!(!collapsed);
    assert_eq!(active_id(&screen), tabs[1]);
}

#[test]
fn a_drop_before_a_group_member_joins_that_group_and_dropping_out_extracts() {
    let (mut shell, screen, tabs) = three_tabs();
    assert_ne!(
        shell
            .handle_operation(Command::AddToNewGroup {
                tabs: vec![tabs[1], tabs[2]],
                color: 3,
            })
            .outcome,
        OperationOutcome::Rejected
    );
    let (group_id, ..) = projected_group(&last(&screen));
    let group = ItemId::parse(&group_id).unwrap();

    // The sidebar reorder path (`SetTabEssential` with `essential: false`) is
    // how the frame commits a drag: before a grouped member joins the group.
    assert_ne!(
        shell
            .handle_operation(Command::SetTabEssential {
                id: tabs[0],
                essential: false,
                before: Some(tabs[2]),
            })
            .outcome,
        OperationOutcome::Rejected
    );
    assert_eq!(shell.items.children(group), &[tabs[1], tabs[0], tabs[2]]);
    assert_eq!(shell.items.get(tabs[0]).unwrap().parent, Some(group));

    // A drop before the group node itself keeps the tab at root before it.
    assert_ne!(
        shell
            .handle_operation(Command::SetTabEssential {
                id: tabs[0],
                essential: false,
                before: Some(group),
            })
            .outcome,
        OperationOutcome::Rejected
    );
    assert_eq!(shell.items.get(tabs[0]).unwrap().parent, None);
    assert_eq!(shell.items.children(group), &[tabs[1], tabs[2]]);
}

#[test]
fn move_group_reorders_whole_groups_before_other_groups_and_root_tabs() {
    let (mut shell, screen, tabs) = three_tabs();
    assert_ne!(
        shell
            .handle_operation(Command::AddToNewGroup {
                tabs: vec![tabs[0]],
                color: 1,
            })
            .outcome,
        OperationOutcome::Rejected
    );
    let (first_id, ..) = projected_group(&last(&screen));
    let first = ItemId::parse(&first_id).unwrap();
    assert_ne!(
        shell
            .handle_operation(Command::AddToNewGroup {
                tabs: vec![tabs[1]],
                color: 2,
            })
            .outcome,
        OperationOutcome::Rejected
    );
    let screen_state = last(&screen);
    let second_node = screen_state
        .nodes
        .iter()
        .filter(|node| matches!(node.kind, SidebarNodeKindView::Group { .. }))
        .map(|node| node.id.clone())
        .find(|id| *id != first_id)
        .expect("second group");
    let second = ItemId::parse(&second_node).unwrap();
    // Move the first group before the second group node.
    assert_ne!(
        shell
            .handle_operation(Command::MoveGroupTo {
                group: first,
                before: Some(second),
            })
            .outcome,
        OperationOutcome::Rejected
    );
    // Then before the remaining root tab.
    assert_ne!(
        shell
            .handle_operation(Command::MoveGroupTo {
                group: first,
                before: Some(tabs[2]),
            })
            .outcome,
        OperationOutcome::Rejected
    );
    let roots = shell
        .items
        .roots(shell.items.get(tabs[2]).unwrap().placement)
        .to_vec();
    let at = roots.iter().position(|id| *id == first).unwrap();
    let tab_at = roots.iter().position(|id| *id == tabs[2]).unwrap();
    assert!(
        at < tab_at,
        "group sits before the root tab it was dropped on"
    );
    assert_eq!(shell.items.children(first), &[tabs[0]]);
    assert_eq!(shell.items.children(second), &[tabs[1]]);
}

#[test]
fn operations_on_foreign_items_are_rejected_and_leave_the_tree_untouched() {
    let (mut shell, _screen, tabs) = three_tabs();
    let unknown = ItemId::generate();
    for command in [
        Command::AddToNewGroup {
            tabs: vec![unknown],
            color: 1,
        },
        Command::AddToExistingGroup {
            tabs: vec![tabs[0]],
            group: unknown,
        },
        Command::RemoveFromGroup {
            tabs: vec![unknown],
        },
        Command::Ungroup { group: unknown },
        Command::SetTabGroupVisuals {
            group: unknown,
            title: Some("x".into()),
            color: None,
            collapsed: None,
        },
        Command::MoveGroupTo {
            group: unknown,
            before: None,
        },
    ] {
        let disposition = shell.handle_operation(command);
        assert_eq!(
            disposition.outcome,
            OperationOutcome::Rejected,
            "an unknown id must be rejected"
        );
    }
    assert!(shell.items.children(tabs[0]).is_empty());
}
