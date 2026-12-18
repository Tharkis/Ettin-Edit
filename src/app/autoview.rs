//! Viewers that open by themselves (2.9): Markdown Preview for Markdown, the
//! JSON Tree for JSON, the table view for CSV and TSV, and the viewers of
//! plugins (2.9.1) for other languages. Looked at once a frame, but decided
//! only when the active tab, its language or its viewer changes, so typing
//! never opens or closes anything.

use std::collections::{BTreeSet, HashMap};

use super::{EttinApp, markdown_preview};
use crate::document::Document;
use crate::table_ui::TableCmd;
use crate::text_tools_ui::TREE_MAX_BYTES;

/// Bigger texts don't turn into tables by themselves: the table is read on
/// the UI thread.
const TABLE_MAX_BYTES: usize = 20 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Viewer {
    MarkdownPreview,
    JsonTree,
    /// The tab itself, shown as a table. Each tab has its own.
    Table,
    /// A plugin's panels, by which start of the plugin it is (see
    /// [`crate::plugins::PluginHost::viewers`]).
    Plugin(u64),
}

const BUILT_IN: [Viewer; 3] = [Viewer::MarkdownPreview, Viewer::JsonTree, Viewer::Table];

/// The built-in viewer made for a language.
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
    /// The user opened the panel for `language` on this tab, so it opens
    /// again here even when it may not open by itself.
    by_hand: bool,
    /// The tab's table opened by itself.
    auto_table: bool,
}

/// The active tab as it is now.
struct ActiveTab<'a> {
    id: u64,
    language: &'a str,
    /// The viewer for the language.
    suited: Option<Viewer>,
    /// The viewers that are open; the table is this tab's.
    open: BTreeSet<Viewer>,
    /// The viewers of the plugins that are running.
    plugins: Vec<Viewer>,
    /// The tab has a table but shows its text.
    table_hidden: bool,
}

/// Which viewers to close on other tabs, and which the user closed.
#[derive(Debug, Default)]
pub(super) struct AutoView {
    tabs: HashMap<u64, TabState>,
    /// The tab that was active at the last look.
    last: Option<u64>,
    /// The viewer for its language then.
    suited: Option<Viewer>,
    /// The viewers open after the last look.
    open: BTreeSet<Viewer>,
    /// The panels to close on a tab they aren't for: they opened by
    /// themselves, or were open on a tab they are for. All tabs share them.
    managed: BTreeSet<Viewer>,
}

impl AutoView {
    /// Compares the active tab with the last look. Returns the viewers to
    /// open (true) and close (false). `allowed` says whether a viewer may
    /// open by itself on this tab.
    fn step(&mut self, tab: &ActiveTab, allowed: impl Fn(Viewer) -> bool) -> Vec<(Viewer, bool)> {
        self.drop_stopped(&tab.plugins);
        let same_tab = self.last == Some(tab.id);
        self.note_closed(tab, same_tab);
        let same_language = self
            .tabs
            .get(&tab.id)
            .is_some_and(|t| t.language == tab.language);
        // The viewer changes too when a plugin starts or stops.
        let changes = if same_tab && same_language && self.suited == tab.suited {
            Vec::new()
        } else {
            self.pick(tab, allowed)
        };
        self.last = Some(tab.id);
        self.suited = tab.suited;
        self.open = tab.open.clone();
        for &(viewer, open) in &changes {
            if open {
                self.open.insert(viewer);
            } else {
                self.open.remove(&viewer);
            }
        }
        self.note_opened(tab.id);
        changes
    }

    /// Forgets the viewers of plugins that stopped: the user didn't close them.
    fn drop_stopped(&mut self, running: &[Viewer]) {
        let there = |v: &Viewer| !matches!(v, Viewer::Plugin(_)) || running.contains(v);
        self.open.retain(there);
        self.managed.retain(there);
        self.suited = self.suited.filter(there);
    }

    /// Viewers open at the last look and closed now were closed by the user.
    fn note_closed(&mut self, tab: &ActiveTab, same_tab: bool) {
        for &viewer in self.open.difference(&tab.open) {
            // Another tab's table says nothing about the last one's.
            if viewer == Viewer::Table && !same_tab {
                continue;
            }
            self.managed.remove(&viewer);
            let Some(state) = self.last.and_then(|id| self.tabs.get_mut(&id)) else {
                continue;
            };
            if viewer == Viewer::Table {
                state.auto_table = false;
            }
            if self.suited == Some(viewer) {
                state.dismissed = true;
                state.by_hand = false;
            }
        }
    }

    /// A panel that is open on a tab it's for closes and opens with that tab
    /// from now on, though the user opened it.
    fn note_opened(&mut self, id: u64) {
        // A table belongs to its tab, so it has nothing to close on others.
        let Some(panel) = self.suited.filter(|v| *v != Viewer::Table) else {
            return;
        };
        if self.open.contains(&panel)
            && self.managed.insert(panel)
            && let Some(state) = self.tabs.get_mut(&id)
        {
            state.by_hand = true;
            state.dismissed = false;
        }
    }

    /// What should open and close, now that the tab, its language or its
    /// viewer changed.
    fn pick(&mut self, tab: &ActiveTab, allowed: impl Fn(Viewer) -> bool) -> Vec<(Viewer, bool)> {
        let mut changes = Vec::new();
        let state = self.tabs.entry(tab.id).or_insert_with(|| TabState {
            language: tab.language.to_owned(),
            // A tab from the last session keeps showing its text.
            dismissed: tab.suited == Some(Viewer::Table) && tab.table_hidden,
            ..Default::default()
        });
        if state.language != tab.language {
            let was_table = viewer_for(&state.language) == Some(Viewer::Table);
            state.language = tab.language.to_owned();
            state.dismissed = false;
            state.by_hand = false;
            if tab.suited != Some(Viewer::Table) {
                state.auto_table = false;
                if was_table && tab.open.contains(&Viewer::Table) {
                    changes.push((Viewer::Table, false));
                }
            }
        }
        let suited = tab
            .suited
            .filter(|&v| !state.dismissed && (state.by_hand || allowed(v)));
        self.managed.retain(|&panel| {
            let stays = suited == Some(panel);
            if !stays {
                changes.push((panel, false));
            }
            stays
        });
        if let Some(viewer) = suited
            && !tab.open.contains(&viewer)
        {
            if viewer == Viewer::Table {
                state.auto_table = true;
            } else {
                self.managed.insert(viewer);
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
            state.by_hand = false;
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
        let plugins: Vec<Viewer> = self
            .plugins
            .viewers()
            .map(|(run, ..)| Viewer::Plugin(run))
            .collect();
        let open: BTreeSet<Viewer> = BUILT_IN
            .iter()
            .chain(&plugins)
            .copied()
            .filter(|&v| self.viewer_open(v))
            .collect();
        let tab = ActiveTab {
            id,
            language: &language,
            suited: self.viewer_for_language(&language),
            table_hidden: !open.contains(&Viewer::Table) && self.tables.contains_key(&id),
            open,
            plugins,
        };
        let mut autoview = std::mem::take(&mut self.autoview);
        let changes = autoview.step(&tab, |v| self.viewer_allowed(v));
        self.autoview = autoview;
        for (viewer, open) in changes {
            self.set_viewer(viewer, open);
        }
    }

    /// The viewer for a language: the built-in one, or else a running
    /// plugin's. Of several plugins, one that may open by itself goes first.
    fn viewer_for_language(&self, language: &str) -> Option<Viewer> {
        viewer_for(language).or_else(|| {
            self.plugins
                .viewers()
                .filter(|(_, _, v)| v.suits(language))
                .min_by_key(|(_, p, v)| !self.settings.plugin_viewer_on(&p.id, &v.id))
                .map(|(run, ..)| Viewer::Plugin(run))
        })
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
        self.viewer_for_language(&self.text_tab()?.syntax)
    }

    fn viewer_open(&self, viewer: Viewer) -> bool {
        match viewer {
            Viewer::MarkdownPreview => self.markdown_preview.shown,
            Viewer::JsonTree => self.json_tree.open,
            Viewer::Table => self.table_shown(self.active),
            Viewer::Plugin(run) => self.plugins.viewer_open(run),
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
            // What is too big is up to the plugin.
            Viewer::Plugin(run) => {
                bytes > 0
                    && self
                        .plugins
                        .viewers()
                        .any(|(r, p, v)| r == run && s.plugin_viewer_on(&p.id, &v.id))
            }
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
            Viewer::Plugin(run) => self.plugins.set_viewer(run, open),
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
    use Viewer::{JsonTree, MarkdownPreview, Plugin, Table};

    const NOTHING: [(Viewer, bool); 0] = [];

    /// The app's side: what is open, and each tab's table.
    #[derive(Default)]
    struct App {
        view: AutoView,
        panels: BTreeSet<Viewer>,
        /// Tab ids with a table, and whether it shows.
        tables: HashMap<u64, bool>,
        off: Vec<Viewer>,
        /// The running plugins' viewers, with the language each is for.
        plugins: Vec<(Viewer, &'static str)>,
    }

    impl App {
        /// One frame with tab `id` active; returns what opened and closed.
        fn frame(&mut self, id: u64, language: &str) -> Vec<(Viewer, bool)> {
            let table = self.tables.get(&id).copied();
            let mut open = self.panels.clone();
            if table == Some(true) {
                open.insert(Table);
            }
            let plugin = self.plugins.iter().find(|(_, l)| *l == language);
            let tab = ActiveTab {
                id,
                language,
                suited: viewer_for(language).or(plugin.map(|(v, _)| *v)),
                open,
                plugins: self.plugins.iter().map(|(v, _)| *v).collect(),
                table_hidden: table == Some(false),
            };
            let changes = self.view.step(&tab, |v| !self.off.contains(&v));
            for &(viewer, open) in &changes {
                match viewer {
                    Table => {
                        self.tables.insert(id, open);
                    }
                    panel if open => self.open(panel),
                    panel => self.close(panel),
                }
            }
            changes
        }

        /// As the user does it, between frames.
        fn open(&mut self, panel: Viewer) {
            self.panels.insert(panel);
        }

        fn close(&mut self, panel: Viewer) {
            self.panels.remove(&panel);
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
        app.close(JsonTree);
        assert_eq!(app.frame(1, "JSON"), NOTHING);
        // Another JSON tab still opens it; coming back closes it again.
        assert_eq!(app.frame(2, "JSON"), [(JsonTree, true)]);
        assert_eq!(app.frame(1, "JSON"), [(JsonTree, false)]);
        assert_eq!(app.frame(1, "JSON"), NOTHING);
        assert_eq!(app.frame(2, "JSON"), [(JsonTree, true)]);
        // Until the language changes, or the tab is closed and opened again.
        app.frame(1, "Rust");
        assert_eq!(app.frame(1, "JSON"), [(JsonTree, true)]);
        app.close(JsonTree);
        app.frame(1, "JSON");
        app.view.forget(1);
        assert_eq!(app.frame(3, "JSON"), [(JsonTree, true)]);
        assert!(!app.view.tabs.contains_key(&1));
    }

    #[test]
    fn a_viewer_opened_on_another_language_stays() {
        let mut app = App::default();
        app.frame(1, "Plain Text");
        app.open(MarkdownPreview);
        assert_eq!(app.frame(1, "Plain Text"), NOTHING);
        assert_eq!(app.frame(2, "Rust"), NOTHING);
        assert_eq!(app.frame(3, "JSON"), [(JsonTree, true)]);
        assert_eq!(app.frame(1, "Plain Text"), [(JsonTree, false)]);
        assert!(app.panels.contains(&MarkdownPreview));
        // On a tab it's for, it's like one that opened by itself.
        assert_eq!(app.frame(4, "Markdown"), NOTHING);
        assert_eq!(app.frame(1, "Plain Text"), [(MarkdownPreview, false)]);
        assert_eq!(app.frame(4, "Markdown"), [(MarkdownPreview, true)]);
    }

    #[test]
    fn a_viewer_opened_on_its_own_language_follows_the_tab() {
        let mut app = App::default();
        app.frame(1, "JSON");
        app.close(JsonTree);
        app.frame(1, "JSON");
        // Opening it again takes back closing it.
        app.open(JsonTree);
        assert_eq!(app.frame(1, "JSON"), NOTHING);
        assert_eq!(app.frame(2, "Rust"), [(JsonTree, false)]);
        assert_eq!(app.frame(1, "JSON"), [(JsonTree, true)]);
        app.close(JsonTree);
        app.frame(1, "JSON");
        app.frame(2, "Rust");
        assert_eq!(app.frame(1, "JSON"), NOTHING);
    }

    /// Switched off in Preferences, a viewer still comes back on the tab it
    /// was opened on by hand, and only there.
    #[test]
    fn a_switched_off_viewer_follows_the_tab_it_was_opened_on() {
        let mut app = App {
            off: vec![JsonTree],
            ..Default::default()
        };
        assert_eq!(app.frame(1, "JSON"), NOTHING);
        app.open(JsonTree);
        assert_eq!(app.frame(1, "JSON"), NOTHING);
        assert_eq!(app.frame(2, "Rust"), [(JsonTree, false)]);
        assert_eq!(app.frame(3, "JSON"), NOTHING);
        assert_eq!(app.frame(1, "JSON"), [(JsonTree, true)]);
        assert_eq!(app.frame(3, "JSON"), [(JsonTree, false)]);
        app.frame(1, "JSON");
        app.close(JsonTree);
        app.frame(1, "JSON");
        app.frame(2, "Rust");
        assert_eq!(app.frame(1, "JSON"), NOTHING);
    }

    #[test]
    fn plugin_viewers_follow_the_tab() {
        let hl7 = Plugin(1);
        let mut app = App {
            // The built-in viewer wins for JSON.
            plugins: vec![(hl7, "HL7"), (Plugin(2), "JSON")],
            ..Default::default()
        };
        assert_eq!(app.frame(1, "HL7"), [(hl7, true)]);
        assert_eq!(app.frame(1, "HL7"), NOTHING);
        assert_eq!(app.frame(2, "JSON"), [(hl7, false), (JsonTree, true)]);
        assert_eq!(app.frame(1, "HL7"), [(JsonTree, false), (hl7, true)]);
        // Closing its panels counts as closing it.
        app.close(hl7);
        assert_eq!(app.frame(1, "HL7"), NOTHING);
        app.frame(3, "Rust");
        assert_eq!(app.frame(1, "HL7"), NOTHING);
        // The plugin's own command opens its panels.
        app.open(hl7);
        assert_eq!(app.frame(1, "HL7"), NOTHING);
        assert_eq!(app.frame(3, "Rust"), [(hl7, false)]);
        assert_eq!(app.frame(1, "HL7"), [(hl7, true)]);
        // Not on a tab it isn't for.
        app.frame(3, "Rust");
        app.open(hl7);
        assert_eq!(app.frame(3, "Rust"), NOTHING);
        assert_eq!(app.frame(4, "Plain Text"), NOTHING);
        assert!(app.panels.contains(&hl7));
    }

    #[test]
    fn plugin_viewers_come_and_go_with_their_plugin() {
        let mut app = App::default();
        assert_eq!(app.frame(1, "HL7"), NOTHING);
        // The plugin starts after the tab opened.
        app.plugins = vec![(Plugin(1), "HL7")];
        assert_eq!(app.frame(1, "HL7"), [(Plugin(1), true)]);
        // It stops, and its panels go: the user didn't close them.
        app.plugins.clear();
        app.close(Plugin(1));
        assert_eq!(app.frame(1, "HL7"), NOTHING);
        assert!(app.view.open.is_empty() && app.view.managed.is_empty());
        app.plugins = vec![(Plugin(2), "HL7")];
        assert_eq!(app.frame(1, "HL7"), [(Plugin(2), true)]);
        // Restarted between two looks.
        app.close(Plugin(2));
        app.plugins = vec![(Plugin(3), "HL7")];
        assert_eq!(app.frame(1, "HL7"), [(Plugin(3), true)]);
        // A tab where the user closed it stays that way.
        app.close(Plugin(3));
        app.frame(1, "HL7");
        app.plugins = vec![(Plugin(4), "HL7")];
        assert_eq!(app.frame(1, "HL7"), NOTHING);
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
        // Another language puts a table away, whoever opened it.
        assert_eq!(app.frame(1, "TSV"), [(Table, true)]);
        assert_eq!(app.frame(1, "Plain Text"), [(Table, false)]);
        app.tables.insert(2, true);
        app.frame(2, "Rust");
        assert_eq!(app.frame(2, "Plain Text"), NOTHING);
        assert_eq!(app.frame(2, "CSV"), NOTHING);
        assert_eq!(app.frame(2, "Plain Text"), [(Table, false)]);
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
            off: vec![Table, JsonTree, Plugin(1)],
            plugins: vec![(Plugin(1), "HL7")],
            ..Default::default()
        };
        assert_eq!(app.frame(1, "CSV"), NOTHING);
        assert_eq!(app.frame(2, "JSON"), NOTHING);
        assert_eq!(app.frame(3, "HL7"), NOTHING);
        assert_eq!(app.frame(4, "Markdown"), [(MarkdownPreview, true)]);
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
        app.close(JsonTree);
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
