//! Viewers that open by themselves (2.9): Markdown Preview for Markdown, the
//! JSON Tree for JSON and the table view for CSV and TSV. Looked at once a
//! frame, but decided only when the active tab or its language changes, so
//! typing never opens or closes anything.

use std::collections::HashMap;

use super::{EttinApp, markdown_preview};
use crate::document::Document;
use crate::table_ui::TableCmd;
use crate::text_tools_ui::TREE_MAX_BYTES;

/// Bigger texts don't turn into tables by themselves: the table is read on
/// the UI thread.
const TABLE_MAX_BYTES: usize = 20 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Viewer {
    MarkdownPreview,
    JsonTree,
    /// The tab itself, shown as a table. Each tab has its own.
    Table,
}

/// The viewers in panels, which all tabs share.
const PANELS: [Viewer; 2] = [Viewer::MarkdownPreview, Viewer::JsonTree];
const VIEWERS: [Viewer; 3] = [Viewer::MarkdownPreview, Viewer::JsonTree, Viewer::Table];

/// One switch per viewer, by `Viewer as usize`.
type Switches = [bool; 3];

/// The viewer made for a language.
pub(super) fn viewer_for(language: &str) -> Option<Viewer> {
    match language {
        "JSON" => Some(Viewer::JsonTree),
        "CSV" | "TSV" => Some(Viewer::Table),
        l if markdown_preview::is_markdown(l, None) => Some(Viewer::MarkdownPreview),
        _ => None,
    }
}

/// What is remembered about a tab until it closes.
#[derive(Debug, Default)]
struct TabState {
    language: String,
    /// The user closed the viewer for `language` on this tab.
    dismissed: bool,
    /// The tab's table opened by itself.
    auto_table: bool,
}

/// The active tab as it is now.
struct ActiveTab<'a> {
    id: u64,
    language: &'a str,
    /// The viewers that are open; the table is this tab's.
    open: Switches,
    /// The tab has a table but shows its text.
    table_hidden: bool,
}

/// Which viewers opened by themselves, and which the user closed.
#[derive(Debug, Default)]
pub(super) struct AutoView {
    tabs: HashMap<u64, TabState>,
    /// The tab that was active at the last look.
    last: Option<u64>,
    /// The viewers open after the last look.
    open: Switches,
    /// The panels that opened by themselves.
    auto: Switches,
}

impl AutoView {
    /// Compares the active tab with the last look. Returns the viewers to
    /// open (true) and close (false). `allowed` says whether a viewer may
    /// open by itself on this tab.
    fn step(&mut self, tab: &ActiveTab, allowed: impl Fn(Viewer) -> bool) -> Vec<(Viewer, bool)> {
        let same_tab = self.last == Some(tab.id);
        self.note_closed(tab, same_tab);
        let same_language = self
            .tabs
            .get(&tab.id)
            .is_some_and(|t| t.language == tab.language);
        let changes = if same_tab && same_language {
            Vec::new()
        } else {
            self.pick(tab, allowed)
        };
        self.last = Some(tab.id);
        self.open = tab.open;
        for &(viewer, open) in &changes {
            self.open[viewer as usize] = open;
        }
        changes
    }

    /// Viewers open at the last look and closed now were closed by the user.
    fn note_closed(&mut self, tab: &ActiveTab, same_tab: bool) {
        for viewer in VIEWERS {
            let i = viewer as usize;
            // Another tab's table says nothing about the last one's.
            let comparable = viewer != Viewer::Table || same_tab;
            if !comparable || !self.open[i] || tab.open[i] {
                continue;
            }
            self.auto[i] = false;
            let Some(state) = self.last.and_then(|id| self.tabs.get_mut(&id)) else {
                continue;
            };
            if viewer == Viewer::Table {
                state.auto_table = false;
            }
            if viewer_for(&state.language) == Some(viewer) {
                state.dismissed = true;
            }
        }
    }

    /// What should open and close, now that the tab or its language changed.
    fn pick(&mut self, tab: &ActiveTab, allowed: impl Fn(Viewer) -> bool) -> Vec<(Viewer, bool)> {
        let wanted = viewer_for(tab.language);
        let mut changes = Vec::new();
        let state = self.tabs.entry(tab.id).or_insert_with(|| TabState {
            language: tab.language.to_owned(),
            // A tab from the last session keeps showing its text.
            dismissed: wanted == Some(Viewer::Table) && tab.table_hidden,
            auto_table: false,
        });
        if state.language != tab.language {
            state.language = tab.language.to_owned();
            state.dismissed = false;
            if wanted != Some(Viewer::Table) && std::mem::take(&mut state.auto_table) {
                changes.push((Viewer::Table, false));
            }
        }
        let suited = wanted.filter(|&v| !state.dismissed && allowed(v));
        for panel in PANELS {
            let i = panel as usize;
            if self.auto[i] && suited != Some(panel) {
                self.auto[i] = false;
                changes.push((panel, false));
            }
        }
        if let Some(viewer) = suited
            && !tab.open[viewer as usize]
        {
            if viewer == Viewer::Table {
                state.auto_table = true;
            } else {
                self.auto[viewer as usize] = true;
            }
            changes.push((viewer, true));
        }
        changes
    }

    /// Keeps a tab's table from opening by itself, so its text can be seen.
    /// Returns true when its table opened by itself before.
    fn keep_text(&mut self, id: u64, language: &str) -> bool {
        let state = self.tabs.entry(id).or_default();
        if state.language != language {
            state.language = language.to_owned();
            state.dismissed = false;
        }
        if viewer_for(language) == Some(Viewer::Table) {
            state.dismissed = true;
        }
        std::mem::take(&mut state.auto_table)
    }

    /// Decides again at the next look, though the tab and its language stay
    /// the same: an empty tab has text now.
    pub fn look_again(&mut self) {
        self.last = None;
    }

    /// Forgets a closed tab.
    pub fn forget(&mut self, id: u64) {
        self.tabs.remove(&id);
    }
}

impl EttinApp {
    /// Opens and closes viewers to suit the active tab. Called each frame.
    pub(super) fn autoview_frame(&mut self) {
        let Some(doc) = self.docs.get(self.active) else {
            return;
        };
        let id = doc.id;
        let language = doc.syntax.clone();
        let table = self.table_shown(self.active);
        let tab = ActiveTab {
            id,
            language: &language,
            open: [self.markdown_preview.shown, self.json_tree.open, table],
            table_hidden: !table && self.tables.contains_key(&id),
        };
        let mut autoview = std::mem::take(&mut self.autoview);
        let changes = autoview.step(&tab, |v| self.viewer_allowed(v));
        self.autoview = autoview;
        for (viewer, open) in changes {
            self.set_viewer(viewer, open);
        }
    }

    /// The active tab, when it is text: not bytes, a workbook or Welcome.
    fn text_tab(&self) -> Option<&Document> {
        let doc = self.docs.get(self.active)?;
        let text = !doc.welcome && !doc.workbook && doc.binary.is_none();
        (text && !self.hex_views.contains_key(&doc.id)).then_some(doc)
    }

    /// Whether the viewer that suits the active tab is open, or `None` when
    /// its language has none.
    pub(super) fn suited_viewer_open(&self) -> Option<bool> {
        self.suited_viewer().map(|v| self.viewer_open(v))
    }

    fn suited_viewer(&self) -> Option<Viewer> {
        viewer_for(&self.text_tab()?.syntax)
    }

    fn viewer_open(&self, viewer: Viewer) -> bool {
        match viewer {
            Viewer::MarkdownPreview => self.markdown_preview.shown,
            Viewer::JsonTree => self.json_tree.open,
            Viewer::Table => self.table_shown(self.active),
        }
    }

    /// View > Toggle Viewer: opens or closes the viewer that suits the
    /// active tab. It counts as done by hand: the next look finds a viewer
    /// it didn't open or close itself.
    pub(super) fn toggle_viewer(&mut self) {
        if let Some(viewer) = self.suited_viewer() {
            match viewer {
                Viewer::Table => self.run_table(TableCmd::ShowAsTable),
                panel => self.set_viewer(panel, !self.viewer_open(panel)),
            }
        }
    }

    /// Whether `viewer` may open by itself on the active tab: it's switched
    /// on in Preferences, and the tab is text that isn't too big for it.
    fn viewer_allowed(&self, viewer: Viewer) -> bool {
        let Some(doc) = self.text_tab() else {
            return false;
        };
        let s = &self.settings;
        let buffer = &doc.editor.buffer;
        let bytes = buffer.rope().len_bytes();
        match viewer {
            Viewer::MarkdownPreview => {
                s.auto_markdown_preview && buffer.len_chars() <= markdown_preview::MAX_CHARS
            }
            // An empty tab has nothing to show yet, and is there to type in.
            Viewer::JsonTree => s.auto_json_tree && (1..=TREE_MAX_BYTES).contains(&bytes),
            Viewer::Table => s.auto_table_view && (1..=TABLE_MAX_BYTES).contains(&bytes),
        }
    }

    fn set_viewer(&mut self, viewer: Viewer, open: bool) {
        match viewer {
            Viewer::MarkdownPreview => {
                if self.markdown_preview.shown != open {
                    self.toggle_markdown_preview();
                }
            }
            Viewer::JsonTree => {
                self.json_tree.open = open;
                self.json_tree_reveal = open;
            }
            Viewer::Table if open => self.show_as_table(),
            Viewer::Table => self.hide_clean_table(self.active),
        }
    }

    /// Shows a tab's text again, unless its table has steps that aren't saved.
    fn hide_clean_table(&mut self, index: usize) {
        let Some(id) = self.docs.get(index).map(|d| d.id) else {
            return;
        };
        if let Some(state) = self.tables.get_mut(&id)
            && !state.tab.is_dirty()
        {
            state.tab.shown = false;
            self.focus_editor = true;
        }
    }

    /// Call before going to a place in the text of tab `index`: a table that
    /// opened by itself would hide it. One the user opened stays.
    pub(super) fn show_text_at(&mut self, index: usize) {
        let Some(doc) = self.docs.get(index) else {
            return;
        };
        if self.autoview.keep_text(doc.id, &doc.syntax) {
            self.hide_clean_table(index);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Viewer::{JsonTree, MarkdownPreview, Table};

    const NOTHING: [(Viewer, bool); 0] = [];

    /// The app's side: what is open, and each tab's table.
    #[derive(Default)]
    struct App {
        view: AutoView,
        panels: [bool; 2],
        /// Tab ids with a table, and whether it shows.
        tables: HashMap<u64, bool>,
        off: Vec<Viewer>,
    }

    impl App {
        /// One frame with tab `id` active; returns what opened and closed.
        fn frame(&mut self, id: u64, language: &str) -> Vec<(Viewer, bool)> {
            let table = self.tables.get(&id).copied();
            let tab = ActiveTab {
                id,
                language,
                open: [self.panels[0], self.panels[1], table == Some(true)],
                table_hidden: table == Some(false),
            };
            let changes = self.view.step(&tab, |v| !self.off.contains(&v));
            for &(viewer, open) in &changes {
                match viewer {
                    Table => {
                        self.tables.insert(id, open);
                    }
                    panel => self.panels[panel as usize] = open,
                }
            }
            changes
        }
    }

    #[test]
    fn viewers_suit_their_languages() {
        assert_eq!(viewer_for("Markdown"), Some(MarkdownPreview));
        assert_eq!(viewer_for("JSON"), Some(JsonTree));
        assert_eq!(viewer_for("CSV"), Some(Table));
        assert_eq!(viewer_for("TSV"), Some(Table));
        for other in ["Plain Text", "Rust", "XML", "JavaScript", ""] {
            assert_eq!(viewer_for(other), None, "{other}");
        }
        // The names are the bundled grammars'.
        let names = crate::highlight::tests::shared().language_names();
        for name in ["Markdown", "JSON", "CSV", "TSV"] {
            assert!(names.iter().any(|n| n == name), "{name}");
        }
    }

    #[test]
    fn panels_follow_the_tab() {
        let mut app = App::default();
        assert_eq!(app.frame(1, "JSON"), [(JsonTree, true)]);
        assert_eq!(app.frame(1, "JSON"), NOTHING);
        assert_eq!(app.frame(2, "Rust"), [(JsonTree, false)]);
        assert_eq!(app.frame(3, "Markdown"), [(MarkdownPreview, true)]);
        assert_eq!(
            app.frame(1, "JSON"),
            [(MarkdownPreview, false), (JsonTree, true)]
        );
        // The language changes on the tab.
        assert_eq!(app.frame(2, "Rust"), [(JsonTree, false)]);
        assert_eq!(app.frame(2, "JSON"), [(JsonTree, true)]);
        assert_eq!(app.frame(2, "Rust"), [(JsonTree, false)]);
    }

    #[test]
    fn a_closed_viewer_stays_closed_on_its_tab() {
        let mut app = App::default();
        app.frame(1, "JSON");
        app.panels[JsonTree as usize] = false;
        assert_eq!(app.frame(1, "JSON"), NOTHING);
        // Another JSON tab still opens it; coming back closes it again.
        assert_eq!(app.frame(2, "JSON"), [(JsonTree, true)]);
        assert_eq!(app.frame(1, "JSON"), [(JsonTree, false)]);
        assert_eq!(app.frame(1, "JSON"), NOTHING);
        assert_eq!(app.frame(2, "JSON"), [(JsonTree, true)]);
        // Until the language changes, or the tab is closed and opened again.
        app.frame(1, "Rust");
        assert_eq!(app.frame(1, "JSON"), [(JsonTree, true)]);
        app.panels[JsonTree as usize] = false;
        app.frame(1, "JSON");
        app.view.forget(1);
        assert_eq!(app.frame(3, "JSON"), [(JsonTree, true)]);
        assert!(!app.view.tabs.contains_key(&1));
    }

    #[test]
    fn a_viewer_opened_by_hand_stays() {
        let mut app = App::default();
        app.frame(1, "Rust");
        app.panels[MarkdownPreview as usize] = true;
        assert_eq!(app.frame(1, "Rust"), NOTHING);
        assert_eq!(app.frame(2, "Markdown"), NOTHING);
        assert_eq!(app.frame(1, "Rust"), NOTHING);
        assert!(app.panels[MarkdownPreview as usize]);
        // Closed and opened again by hand, it's the user's too.
        app.frame(3, "JSON");
        app.panels[JsonTree as usize] = false;
        app.frame(3, "JSON");
        app.panels[JsonTree as usize] = true;
        app.frame(3, "JSON");
        assert_eq!(app.frame(1, "Rust"), NOTHING);
        assert!(app.panels[JsonTree as usize]);
    }

    #[test]
    fn tables_belong_to_their_tab() {
        let mut app = App::default();
        assert_eq!(app.frame(1, "CSV"), [(Table, true)]);
        assert_eq!(app.frame(2, "Rust"), NOTHING);
        assert_eq!(app.frame(1, "CSV"), NOTHING);
        // Show as Text.
        app.tables.insert(1, false);
        assert_eq!(app.frame(1, "CSV"), NOTHING);
        app.frame(2, "Rust");
        assert_eq!(app.frame(1, "CSV"), NOTHING);
        // Another language puts an automatic table away, not the user's.
        assert_eq!(app.frame(1, "TSV"), [(Table, true)]);
        assert_eq!(app.frame(1, "Plain Text"), [(Table, false)]);
        app.tables.insert(2, true);
        app.frame(2, "Rust");
        assert_eq!(app.frame(2, "CSV"), NOTHING);
        assert_eq!(app.frame(2, "Plain Text"), NOTHING);
    }

    #[test]
    fn restored_tabs_keep_their_state() {
        let mut app = App::default();
        app.tables.insert(1, false);
        app.tables.insert(2, true);
        assert_eq!(app.frame(1, "CSV"), NOTHING);
        assert_eq!(app.frame(2, "CSV"), NOTHING);
        // A hidden table says nothing about the JSON Tree.
        app.tables.insert(3, false);
        assert_eq!(app.frame(3, "JSON"), [(JsonTree, true)]);
    }

    #[test]
    fn switched_off_or_too_big_opens_nothing() {
        let mut app = App {
            off: vec![Table, JsonTree],
            ..Default::default()
        };
        assert_eq!(app.frame(1, "CSV"), NOTHING);
        assert_eq!(app.frame(2, "JSON"), NOTHING);
        assert_eq!(app.frame(3, "Markdown"), [(MarkdownPreview, true)]);
    }

    /// A new tab that starts in JSON is empty, so nothing opens until text
    /// is pasted into it.
    #[test]
    fn a_paste_into_an_empty_tab_looks_again() {
        let mut app = App {
            off: vec![JsonTree],
            ..Default::default()
        };
        assert_eq!(app.frame(1, "JSON"), NOTHING);
        app.off.clear();
        assert_eq!(app.frame(1, "JSON"), NOTHING);
        app.view.look_again();
        assert_eq!(app.frame(1, "JSON"), [(JsonTree, true)]);
        // A viewer the user closed stays closed.
        app.panels[JsonTree as usize] = false;
        app.frame(1, "JSON");
        app.view.look_again();
        assert_eq!(app.frame(1, "JSON"), NOTHING);
    }

    #[test]
    fn going_to_a_place_keeps_the_text() {
        let mut app = App::default();
        // Before the tab was ever looked at.
        assert!(!app.view.keep_text(1, "CSV"));
        assert_eq!(app.frame(1, "CSV"), NOTHING);
        // After its table opened by itself.
        assert_eq!(app.frame(2, "CSV"), [(Table, true)]);
        assert!(app.view.keep_text(2, "CSV"));
        app.tables.insert(2, false);
        assert_eq!(app.frame(2, "CSV"), NOTHING);
        // A table the user opened is left alone.
        app.tables.insert(3, true);
        app.frame(3, "CSV");
        assert!(!app.view.keep_text(3, "CSV"));
    }
}
