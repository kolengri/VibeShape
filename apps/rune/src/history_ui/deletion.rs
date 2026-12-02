use std::collections::BTreeSet;

use super::{Editor, HistoryUi, caption};
use crate::button;
use rune::{El, Key, KeyEvent, Mods, Tx, col, row};
use serde_json::json;
use vibeshape_workbench::history::{Feature, repair::DeletePlan};

#[derive(Default)]
pub(super) struct Controls {
    features: Selection<u64>,
    bodies: Selection<String>,
    plan: Option<(u64, DeletePlan)>,
}

#[derive(Default)]
struct Selection<T: Ord> {
    items: BTreeSet<T>,
    anchor: Option<T>,
}

impl<T: Ord + Clone> Selection<T> {
    fn click(&mut self, value: T, order: &[T], mods: Mods) {
        let toggle = mods.ctrl || mods.cmd;
        if mods.shift
            && let Some(anchor) = self.anchor.as_ref()
            && let Some(from) = order.iter().position(|v| v == anchor)
            && let Some(to) = order.iter().position(|v| v == &value)
        {
            if !toggle {
                self.items.clear();
            }
            self.items
                .extend(order[from.min(to)..=from.max(to)].iter().cloned());
            return;
        }
        if !toggle {
            self.items.clear();
        }
        if !toggle || !self.items.remove(&value) {
            self.items.insert(value.clone());
        }
        self.anchor = Some(value);
    }
}

impl HistoryUi {
    pub(super) fn click_feature(&mut self, id: u64, mods: Mods) {
        self.deletion.plan = None;
        self.deletion.bodies = Default::default();
        let order = self
            .snapshot
            .features
            .iter()
            .map(|f| f.id)
            .collect::<Vec<_>>();
        let selection = &mut self.deletion.features;
        selection.click(id, &order, mods);
        let feature = if selection.items.contains(&id) {
            Some(id)
        } else {
            selection.items.last().copied()
        };
        self.variables_open = false;
        self.folders.open = false;
        self.select(feature);
    }
    pub(super) fn selected(&self, id: u64) -> bool {
        self.deletion.features.items.contains(&id)
    }
    pub(crate) fn accept_delete_plan(&mut self, revision: u64, plan: DeletePlan) {
        self.variables_open = false;
        self.folders.open = false;
        self.deletion.plan = Some((revision, plan));
    }
}

pub(super) fn ask(s: &mut Editor, id: u64) {
    let ids = if s.general.history.selected(id) {
        s.general
            .history
            .deletion
            .features
            .items
            .iter()
            .copied()
            .collect()
    } else {
        vec![id]
    };
    s.action(|s| s.prepare_history_delete(ids));
}

pub(crate) fn body_pressed(s: &Editor, name: &str) -> bool {
    s.general.history.deletion.bodies.items.contains(name)
}

pub(crate) fn click_body(s: &mut Editor, name: &str, mods: Mods) {
    let filter = s.general.tree_filter.text.trim().to_lowercase();
    let order = s
        .general
        .body_entries
        .iter()
        .filter(|b| b.name.to_lowercase().contains(&filter) || "body".contains(&filter))
        .map(|b| b.name.clone())
        .collect::<Vec<_>>();
    let h = &mut s.general.history;
    h.deletion.plan = None;
    h.deletion.features = Default::default();
    h.deletion.bodies.click(name.to_owned(), &order, mods);
    let primary = if h.deletion.bodies.items.contains(name) {
        Some(name.to_owned())
    } else {
        h.deletion.bodies.items.last().cloned()
    };
    if let Some(primary) = primary {
        s.select_model_body(&primary)
    } else {
        s.clear_model_hit();
    }
}

fn ask_parts(s: &mut Editor, names: BTreeSet<String>) {
    let entries = &s.general.body_entries;
    let owners: BTreeSet<_> = entries
        .iter()
        .filter(|b| names.contains(&b.name))
        .map(|b| b.feature)
        .collect();
    if owners.is_empty()
        || entries
            .iter()
            .any(|b| owners.contains(&b.feature) && !names.contains(&b.name))
    {
        s.message = "Select every body owned by the feature, or select its History entry.".into();
        return;
    }
    s.general.selection.open = false;
    s.action(|s| s.prepare_history_delete(owners.into_iter().collect()));
}

pub(crate) fn from_part(s: &mut Editor) {
    if let Some(hit) = &s.general.hit {
        ask_parts(s, BTreeSet::from([hit.body.clone()]));
    }
}
pub(crate) fn key(s: &mut Editor, event: &KeyEvent, tx: &Tx) -> bool {
    if event.key == Key::Escape && s.general.history.deletion.plan.is_some()
        && !s.shortcuts.open() && !s.settings.open() && !s.projects.choosing() {
        s.general.history.deletion.plan = None;
        return true;
    }
    if tx.key_repeat()
        || s.shortcuts.open()
        || s.settings.open()
        || s.projects.choosing()
        || !s.timeline_editable()
        || s.general.busy()
        || s.general.history.deletion.plan.is_some()
        || !matches!(event.key, Key::Delete | Key::Backspace)
        || event.mods.shift
        || event.mods.ctrl
        || event.mods.cmd
        || event.mods.alt
    {
        return false;
    }
    let Some(key) = tx.focused() else {
        return false;
    };
    if let Some(id) = key
        .strip_prefix("history-feature-")
        .and_then(|id| id.parse().ok())
    {
        ask(s, id);
    } else if let Some(name) = key.strip_prefix("tree-body-") {
        let selected = &s.general.history.deletion.bodies.items;
        let names = if selected.contains(name) {
            selected.clone()
        } else {
            BTreeSet::from([name.into()])
        };
        ask_parts(s, names);
    } else {
        return false;
    }
    true
}

pub(super) fn confirmation(s: &Editor) -> Option<El> {
    let (revision, plan) = s.general.history.deletion.plan.as_ref()?;
    let active = *revision == s.general.source_revision && !s.general.busy();
    let ids = plan.requested.clone();
    let revision = *revision;
    let mut list = col()
        .padding(12.)
        .gap(6.)
        .role("group")
        .label("Confirm feature deletion")
        .child(caption("Delete from History?"));
    for item in &plan.removed {
        list = list.child(caption(&item.name));
    }
    if !plan.affected.is_empty() {
        list = list.child(caption("These features will need replacement inputs."));
        for item in &plan.affected {
            list = list.child(caption(&item.name));
        }
    }
    Some(
        list.child(
            row()
                .gap(6.)
                .child(
                    button("delete-cancel", "Cancel", true)
                        .on_press(|s: &mut Editor| s.general.history.deletion.plan = None),
                )
                .child(
                    button("delete-confirm", "Confirm deletion", active).on_press(
                        move |s: &mut Editor| {
                            if s.general.source_revision == revision {
                                s.general.history.deletion.plan = None;
                                s.action(|s| {
                                    s.run_general(
                                        "timeline.delete",
                                        json!({"features":ids}).to_string(),
                                    )
                                });
                            }
                        },
                    ),
                ),
        ),
    )
}

pub(super) fn replacements(s: &Editor, f: &Feature) -> El {
    let mut list = col().gap(4.);
    for lost in &f.missing {
        let exists = s
            .general
            .history
            .snapshot
            .features
            .iter()
            .any(|f| f.id == lost.id);
        list = list.child(caption(&format!(
            "{} · {}",
            if exists {
                "Waiting for repair"
            } else {
                "Missing input"
            },
            lost.name
        )));
        if exists {
            continue;
        }
        for possible in s
            .general
            .history
            .snapshot
            .features
            .iter()
            .take_while(|p| p.id != f.id)
            .filter(|p| {
                !p.suppressed
                    && p.missing.is_empty()
                    && (!lost.kind.eq_ignore_ascii_case("sketch")
                        || p.kind.eq_ignore_ascii_case("sketch"))
            })
        {
            let (feature, missing, replacement) = (f.id, lost.id, possible.id);
            let rev = s.general.source_revision;
            list=list.child(button("replace-input",&format!("Use {}",possible.name),!s.general.busy())
            .key(format!("repair-{feature}-{missing}-{replacement}")).on_press(move|s:&mut Editor|{
                if rev==s.general.source_revision {
                    s.action(|s|s.run_general(vibeshape_workbench::history::repair::REPLACE,json!({ "feature":feature,"missing":missing,"replacement":replacement }).to_string()));
                }
            }));
        }
    }
    list
}
