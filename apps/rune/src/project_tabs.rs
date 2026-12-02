use std::collections::BTreeSet;

use rune::AppHandle;
use serde::{Deserialize, Serialize};
use vibeshape_projects::{Catalog, MAX_PROJECTS, ProjectId};

use crate::Editor;

const RECENT_LIMIT: usize = 12;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Route {
    Library,
    Project(ProjectId),
    Invalid,
}

impl Route {
    fn parse(value: Option<&str>) -> Self {
        match value {
            None => Self::Library,
            Some(text) => match text.parse::<ProjectId>() {
                Ok(id) if id > 0 && id.to_string() == text => Self::Project(id),
                _ => Self::Invalid,
            },
        }
    }
}

#[derive(Default, Deserialize, Serialize)]
pub(super) struct State {
    opened: Vec<ProjectId>,
    recent: Vec<ProjectId>,
}

impl State {
    pub fn reconcile(&mut self, catalog: &Catalog) {
        let known: BTreeSet<_> = catalog.projects.iter().map(|project| project.id).collect();
        self.opened.retain(|id| known.contains(id));
        self.recent.retain(|id| known.contains(id));
    }

    pub fn visit(&mut self, id: ProjectId) {
        if !self.opened.contains(&id) && self.opened.len() < MAX_PROJECTS {
            self.opened.push(id);
        }
        self.recent.retain(|recent| *recent != id);
        self.recent.insert(0, id);
        self.recent.truncate(RECENT_LIMIT);
    }

    pub fn close(&mut self, id: ProjectId) {
        self.opened.retain(|tab| *tab != id);
    }

    pub fn neighbor(&self, id: ProjectId) -> Option<ProjectId> {
        let position = self.opened.iter().position(|tab| *tab == id)?;
        self.opened
            .get(position + 1)
            .or_else(|| position.checked_sub(1).and_then(|i| self.opened.get(i)))
            .copied()
    }

    pub fn opened(&self) -> impl ExactSizeIterator<Item = ProjectId> + '_ {
        self.opened.iter().copied()
    }

    pub fn recent(&self) -> impl Iterator<Item = ProjectId> + '_ {
        self.recent.iter().copied()
    }

    #[cfg(any(target_arch = "wasm32", test))]
    fn decode(value: &str) -> Self {
        if value.len() > 16 * 1024 {
            return Self::default();
        }
        let mut state: Self = serde_json::from_str(value).unwrap_or_default();
        let unique = |ids: &mut Vec<ProjectId>, limit: usize| {
            let mut seen = BTreeSet::new();
            ids.retain(|id| *id != 0 && seen.insert(*id));
            ids.truncate(limit);
        };
        unique(&mut state.opened, MAX_PROJECTS);
        unique(&mut state.recent, RECENT_LIMIT);
        state
    }
}

pub(super) fn startup(app: Option<&AppHandle<Editor>>) -> (State, Route) {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(app) = app {
            browser::listen(app.clone());
        }
        let state = browser::read_tabs().map_or_else(State::default, |value| State::decode(&value));
        (state, Route::parse(browser::read_project().as_deref()))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = app;
        (State::default(), Route::parse(None))
    }
}

pub(super) fn write_route(project: Option<ProjectId>, replace: bool) {
    #[cfg(target_arch = "wasm32")]
    browser::write_project(
        &project.map(|id| id.to_string()).unwrap_or_default(),
        replace,
    );
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (project, replace);
}

pub(super) fn persist(state: &State) {
    #[cfg(target_arch = "wasm32")]
    if let Ok(value) = serde_json::to_string(state) {
        browser::write_tabs(&value);
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = state;
}

#[cfg(target_arch = "wasm32")]
mod browser {
    use std::cell::RefCell;
    use wasm_bindgen::{JsCast, prelude::*};

    use super::{AppHandle, Editor, Route};

    #[wasm_bindgen(inline_js = r#"
const storageKey = 'vibeshape.rune.open-project-tabs.v1';
export function readProject() {
    const ids = new URL(location.href).searchParams.getAll('project');
    return ids.length === 0 ? undefined : ids.length === 1 ? ids[0] : '';
}
export function writeProject(id, replace) {
    const url = new URL(location.href);
    if (id) url.searchParams.set('project', id);
    else url.searchParams.delete('project');
    if (url.href !== location.href) {
        if (replace) history.replaceState(history.state, '', url);
        else history.pushState(history.state, '', url);
    }
}
export function readTabs() {
    try { return localStorage.getItem(storageKey) ?? undefined; }
    catch { return undefined; }
}
export function writeTabs(data) {
    try { localStorage.setItem(storageKey, data); }
    catch {}
}
let previousListener;
export function subscribe(callback) {
    if (previousListener) window.removeEventListener('popstate', previousListener);
    window.addEventListener('popstate', callback);
    previousListener = callback;
}
"#)]
    extern "C" {
        #[wasm_bindgen(js_name = readProject)]
        pub fn read_project() -> Option<String>;
        #[wasm_bindgen(js_name = writeProject)]
        pub fn write_project(id: &str, replace: bool);
        #[wasm_bindgen(js_name = readTabs)]
        pub fn read_tabs() -> Option<String>;
        #[wasm_bindgen(js_name = writeTabs)]
        pub fn write_tabs(data: &str);
        fn subscribe(callback: &js_sys::Function);
    }

    thread_local! {
        static LISTENER: RefCell<Option<Closure<dyn Fn()>>> = const { RefCell::new(None) };
    }

    pub(super) fn listen(app: AppHandle<Editor>) {
        let listener = Closure::<dyn Fn()>::new(move || {
            let route = Route::parse(read_project().as_deref());
            app.update(move |editor, _| editor.browser_project_route(route));
        });
        subscribe(listener.as_ref().unchecked_ref());
        LISTENER.with(|slot| *slot.borrow_mut() = Some(listener));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visits_do_not_reorder_open_tabs_and_closed_tabs_remain_recent() {
        let mut tabs = State::default();
        for id in [5, 6, 9, 5] {
            tabs.visit(id);
        }
        assert_eq!(tabs.opened().collect::<Vec<_>>(), [5, 6, 9]);
        assert_eq!(tabs.recent().collect::<Vec<_>>(), [5, 9, 6]);
        assert_eq!(tabs.neighbor(6), Some(9));
        tabs.close(6);
        assert_eq!(tabs.neighbor(9), Some(5));
        assert_eq!(tabs.recent().collect::<Vec<_>>(), [5, 9, 6]);
    }

    #[test]
    fn browser_ids_are_canonical_and_local_preferences_reject_overflows() {
        assert_eq!(Route::parse(None), Route::Library);
        assert_eq!(Route::parse(Some("7")), Route::Project(7));
        for id in ["", "0", "007", "+7", "18446744073709551616"] {
            assert_eq!(Route::parse(Some(id)), Route::Invalid);
        }
        let decoded = State::decode(r#"{"opened":[2,0,2,7],"recent":[9,7,9]}"#);
        assert_eq!(decoded.opened().collect::<Vec<_>>(), [2, 7]);
        assert_eq!(decoded.recent().collect::<Vec<_>>(), [9, 7]);
        assert_eq!(State::decode(&"x".repeat(16 * 1024 + 1)).opened().len(), 0);
    }
}
