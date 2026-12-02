use std::collections::{BTreeMap, BTreeSet};

use super::*;

#[derive(Default)]
pub(super) struct Controls {
    pub open: bool,
    name: TextEdit,
    folder: Option<u64>,
    selected: BTreeSet<u64>,
    collapsed: BTreeSet<u64>,
}

pub(super) fn tree(s: &Editor) -> El {
    let h = &s.general.history;
    let mut list = col().gap(2.).label("Model history").role("group");
    let filter = s.general.tree_filter.text.trim().to_lowercase();
    if !filter.is_empty() {
        for feature in &h.snapshot.features {
            if feature.name.to_lowercase().contains(&filter)
                || feature.kind.to_lowercase().contains(&filter)
            {
                list = list.child(super::feature_button(s, feature));
            }
        }
        return list;
    }
    let groups: BTreeMap<_, _> = h.snapshot.folders.iter().map(|g| (g.id, g)).collect();
    let inside: BTreeMap<_, _> = groups
        .values()
        .flat_map(|g| g.features.iter().map(|&f| (f, g.id)))
        .collect();
    // Sort siblings by their earliest timeline entry. Empty folders follow authored features.
    let mut order = BTreeMap::new();
    for (index, f) in h.snapshot.features.iter().enumerate() {
        let mut parent = inside.get(&f.id).copied();
        while let Some(id) = parent {
            if order.contains_key(&id) {
                break;
            }
            order.insert(id, index);
            parent = groups.get(&id).and_then(|g| g.parent);
        }
    }
    let mut members: BTreeMap<Option<u64>, Vec<(usize, bool, u64)>> = BTreeMap::new();
    for (i, f) in h.snapshot.features.iter().enumerate() {
        members
            .entry(inside.get(&f.id).copied())
            .or_default()
            .push((i, false, f.id));
    }
    for g in groups.values() {
        members.entry(g.parent).or_default().push((
            order.get(&g.id).copied().unwrap_or(usize::MAX),
            true,
            g.id,
        ));
    }
    for rows in members.values_mut() {
        rows.sort_unstable_by(|a, b| b.cmp(a));
    }
    let mut stack = members
        .remove(&None)
        .unwrap_or_default()
        .into_iter()
        .map(|(_, group, id)| (0usize, group, id))
        .collect::<Vec<_>>();
    let features: BTreeMap<_, _> = h.snapshot.features.iter().map(|f| (f.id, f)).collect();
    while let Some((depth, group, id)) = stack.pop() {
        let offset = (depth.min(6) * 9) as f32;
        if group {
            let folder = groups[&id];
            let collapsed = h.folders.collapsed.contains(&id);
            list = list.child(
                button("tree-folder", &folder.name, true)
                    .key(format!("tree-folder-{id}"))
                    .ml(offset)
                    .expanded(!collapsed)
                    .on_press(move |s: &mut Editor| {
                        let set = &mut s.general.history.folders.collapsed;
                        if !set.remove(&id) {
                            set.insert(id);
                        }
                    }),
            );
            if !collapsed {
                stack.extend(
                    members
                        .remove(&Some(id))
                        .unwrap_or_default()
                        .into_iter()
                        .map(|(_, g, i)| (depth + 1, g, i)),
                );
            }
        } else if let Some(feature) = features.get(&id) {
            list = list.child(super::feature_button(s, feature).ml(offset));
        }
    }
    list.child(
        button("organize-history", "Organize history", !s.general.busy()).on_press(
            |s: &mut Editor| {
                s.general.history.folders.open = true;
                s.show_model_task = true;
            },
        ),
    )
}

pub(super) fn panel(s: &Editor) -> El {
    let h = &s.general.history;
    let ui = &h.folders;
    let enabled = !s.general.busy();
    let selected: Vec<_> = h
        .snapshot
        .features
        .iter()
        .filter(|f| ui.selected.contains(&f.id))
        .map(|f| f.id)
        .collect();
    let folder = h.snapshot.folders.iter().find(|f| Some(f.id) == ui.folder);
    let name = ui.name.text.trim();
    let mut p = col()
        .gap(5.)
        .padding(10.)
        .child(caption("History folders"))
        .child(
            input(&ui.name, "Folder name", "history-folder-name")
                .on_edit(|s: &mut Editor| &mut s.general.history.folders.name),
        )
        .child(command(
            "folder-create",
            "Create folder",
            enabled && !name.is_empty(),
            "timeline.group",
            json!({"name":name,"features":selected,"parent":folder.map(|f|f.id)}),
        ))
        .child(command(
            "folder-root",
            "Move selected features to root",
            enabled && !selected.is_empty(),
            "timeline.move_to_group",
            json!({"features":selected}),
        ));
    if let Some(f) = folder {
        p = p
            .child(command(
                "folder-rename",
                "Rename folder",
                enabled && !name.is_empty() && f.name != name,
                "timeline.rename_group",
                json!({"group":f.id,"name":name}),
            ))
            .child(command(
                "folder-add",
                "Move selected features here",
                enabled && !selected.is_empty(),
                "timeline.move_to_group",
                json!({"group":f.id,"features":selected}),
            ))
            .child(command(
                "folder-remove",
                "Dissolve folder",
                enabled,
                "timeline.ungroup",
                json!({"group":f.id}),
            ));
    }
    p = p.child(
        button("folder-root-select", "Timeline root", enabled)
            .checked(folder.is_none())
            .on_press(|s: &mut Editor| {
                let c = &mut s.general.history.folders;
                c.folder = None;
                c.name = TextEdit::new("");
            }),
    );
    for f in &h.snapshot.folders {
        let id = f.id;
        let name = f.name.clone();
        p = p.child(
            button("folder-select", &name, enabled)
                .key(format!("folder-pick-{id}"))
                .checked(ui.folder == Some(id))
                .on_press(move |s: &mut Editor| {
                    let c = &mut s.general.history.folders;
                    c.folder = Some(id);
                    c.name = TextEdit::new(name.clone());
                }),
        );
    }
    for f in &h.snapshot.features {
        let id = f.id;
        p = p.child(
            button("folder-feature", &f.name, enabled)
                .key(format!("folder-feature-{id}"))
                .checked(ui.selected.contains(&id))
                .on_press(move |s: &mut Editor| {
                    let selection = &mut s.general.history.folders.selected;
                    if !selection.remove(&id) {
                        selection.insert(id);
                    }
                }),
        );
    }
    p.child(
        button("folders-done", "Done", enabled)
            .on_press(|s: &mut Editor| s.general.history.folders.open = false),
    )
}
