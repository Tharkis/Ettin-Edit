//! The toolbar: tabs of grouped command buttons above the document tabs,
//! like an Office ribbon. Users choose which commands it shows (any menu
//! command, plugin commands and saved macros); the layout is kept in
//! `toolbar.json` in the config folder, and the defaults are used while that
//! file doesn't exist.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use egui_phosphor::regular as ph;
use serde::{Deserialize, Serialize};

use crate::actions::{self, Action};
use crate::editor::lines::{CaseKind, SortKind, TrimKind};
use crate::tools::convert::DataFormat;
use crate::tools::json::JsonOp;
use crate::tools::mime::MimeOp;
use crate::tools::transform::{HashKind, TransformOp};
use crate::tools::xml::XmlOp;
use crate::transform_ui::DialogKind;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Size {
    /// A tall button with the icon above the label.
    Large,
    /// A short button with the icon beside the label; three fit in a column.
    #[default]
    Small,
}

/// A button on the toolbar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// The command, as [`actions::command_key`] writes it.
    pub command: String,
    /// The label to show instead of the command's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// A Phosphor icon name (like `star`) to show instead of the command's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default)]
    pub size: Size,
}

impl Item {
    pub fn new(action: &Action, size: Size) -> Self {
        Self {
            command: actions::command_key(action),
            label: None,
            icon: None,
            size,
        }
    }

    #[cfg(test)]
    pub fn action(&self) -> Option<Action> {
        serde_json::from_str(&self.command).ok()
    }
}

/// A tab or group name: a built-in one follows the interface language until
/// the user renames it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Name {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// The translation id of a built-in name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

impl Name {
    pub fn user(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            id: None,
        }
    }

    fn builtin(id: &str) -> Self {
        Self {
            text: String::new(),
            id: Some(id.to_owned()),
        }
    }

    pub fn show(&self) -> String {
        match &self.id {
            Some(id) => crate::i18n::tr(id),
            None => self.text.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub name: Name,
    #[serde(default)]
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tab {
    pub name: Name,
    /// Hidden tabs stay in the layout but aren't shown.
    #[serde(default = "yes")]
    pub visible: bool,
    #[serde(default)]
    pub groups: Vec<Group>,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    #[serde(default = "version")]
    pub version: u32,
    pub tabs: Vec<Tab>,
}

fn version() -> u32 {
    1
}

/// The layout version this build writes. Layouts saved by older versions get
/// the default groups added since then (see [`Layout::upgrade`]).
pub const LAYOUT_VERSION: u32 = 8;

pub const FILE_NAME: &str = "toolbar.json";

pub fn layout_path() -> Option<PathBuf> {
    crate::settings::config_dir().map(|d| d.join(FILE_NAME))
}

impl Layout {
    /// The saved layout, or the default one. An unreadable file gives an
    /// error message and the defaults (the file is left alone).
    pub fn load() -> (Self, Option<String>) {
        let Some(path) = layout_path() else {
            return (Self::default(), None);
        };
        match std::fs::read_to_string(&path) {
            Err(_) => (Self::default(), None),
            Ok(text) => match serde_json::from_str(&text) {
                Ok(mut layout) => {
                    let _ = Layout::upgrade(&mut layout);
                    (layout, None)
                }
                Err(e) => (
                    Self::default(),
                    Some(t!(
                        "toolbar-read-failed",
                        path = path.display().to_string(),
                        error = e.to_string()
                    )),
                ),
            },
        }
    }

    /// Writes the layout, or removes the file when it is the default one so
    /// later versions' defaults apply.
    pub fn save(&self) -> Result<(), String> {
        let Some(path) = layout_path() else {
            return Ok(());
        };
        if *self == Self::default() {
            return match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            };
        }
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| {
            t!(
                "toolbar-save-failed",
                path = path.display().to_string(),
                error = e.to_string()
            )
        })
    }

    /// Adds the default groups that came after the version this layout was
    /// saved by, so a customised toolbar still gets new buttons. Groups go to
    /// the end of their built-in tab; a tab the user removed or renamed, or a
    /// group already there, is left alone. True when something was added.
    pub fn upgrade(&mut self) -> bool {
        let mut added = false;
        if self.version < 2 {
            // 2 (Ettin Edit 1.7): the Help group on Home, so the Help menu
            // can be reached while the menu bar is hidden.
            added |= self.add_default_group("toolbar-tab-home", "toolbar-group-help");
        }
        if self.version < 3 {
            // 3 (Ettin Edit 1.9.5): the Transform tab, after Edit.
            added |= self.add_default_tab("toolbar-tab-transform", "toolbar-tab-edit");
        }
        if self.version < 4 {
            // 4 (Ettin Edit 2.0): the Recipes group, first on the Transform tab.
            let recipes = self.add_default_group("toolbar-tab-transform", "toolbar-group-recipes");
            added |= recipes;
            if recipes
                && let Some(tab) = self
                    .tabs
                    .iter_mut()
                    .find(|t| t.name.id.as_deref() == Some("toolbar-tab-transform"))
                && let Some(last) = tab.groups.pop()
            {
                tab.groups.insert(0, last);
            }
        }
        if self.version < 5 {
            // 5 (Ettin Edit 2.0.2): "JSON to YAML" buttons became "To YAML",
            // which reads the text as whatever format it is in.
            added |= self.use_convert_to();
        }
        if self.version < 6 {
            // 6 (Ettin Edit 2.1): Home shows transforms first. A Home tab
            // the user never changed gets the new one, and its Clipboard,
            // Undo, Tabs and Search buttons move to the Edit tab. A changed
            // Home is left alone (Help is under ? beside the tab names).
            added |= self.use_transform_home();
        }
        if self.version < 7 {
            // 7 (Ettin Edit 2.3): Markdown Preview became built in, so it
            // joins the View tab's Panels group.
            added |= self.add_default_item(
                "toolbar-tab-view",
                "toolbar-group-panels",
                &Action::ToggleMarkdownPreview,
            );
        }
        if self.version < 8 {
            // 8 (Ettin Edit 2.9): Toggle Viewer, after Markdown Preview.
            added |= self.add_default_item(
                "toolbar-tab-view",
                "toolbar-group-panels",
                &Action::ToggleViewer,
            );
        }
        self.version = self.version.max(LAYOUT_VERSION);
        added
    }

    /// Adds a default button to the end of a group the user still has,
    /// unless it is already somewhere in the layout.
    fn add_default_item(&mut self, tab_id: &str, group_id: &str, action: &Action) -> bool {
        let is = |name: &Name, id: &str| name.id.as_deref() == Some(id);
        let anywhere = self
            .tabs
            .iter()
            .flat_map(|t| &t.groups)
            .flat_map(|g| &g.items)
            .any(|i| i.command == actions::command_key(action));
        if anywhere {
            return false;
        }
        let Some(item) = Self::default()
            .tabs
            .into_iter()
            .flat_map(|t| t.groups)
            .flat_map(|g| g.items)
            .find(|i| i.command == actions::command_key(action))
        else {
            return false;
        };
        let Some(group) = self
            .tabs
            .iter_mut()
            .filter(|t| is(&t.name, tab_id))
            .flat_map(|t| t.groups.iter_mut())
            .find(|g| is(&g.name, group_id))
        else {
            return false;
        };
        group.items.push(item);
        true
    }

    /// Replaces a Home tab that is the 2.0 default with the 2.1 one, and
    /// adds the groups that left Home to the start of the Edit tab.
    fn use_transform_home(&mut self) -> bool {
        let is = |name: &Name, id: &str| name.id.as_deref() == Some(id);
        let Some(home) = self
            .tabs
            .iter_mut()
            .find(|t| is(&t.name, "toolbar-tab-home"))
        else {
            return false;
        };
        let old = home_2_0();
        if home.groups != old.groups {
            return false;
        }
        let defaults = Self::default();
        let new_home = defaults
            .tabs
            .iter()
            .find(|t| is(&t.name, "toolbar-tab-home"))
            .expect("the default layout has Home")
            .clone();
        home.groups = new_home.groups;
        let moved: Vec<Group> = defaults
            .tabs
            .iter()
            .find(|t| is(&t.name, "toolbar-tab-edit"))
            .map(|t| {
                t.groups
                    .iter()
                    .filter(|g| {
                        g.name
                            .id
                            .as_deref()
                            .is_some_and(|id| EDIT_GROUPS_FROM_HOME.contains(&id))
                    })
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        if let Some(edit) = self
            .tabs
            .iter_mut()
            .find(|t| is(&t.name, "toolbar-tab-edit"))
        {
            let mut at = 0;
            for group in moved {
                let id = group.name.id.clone();
                if !edit.groups.iter().any(|g| g.name.id == id) {
                    edit.groups.insert(at, group);
                    at += 1;
                }
            }
        }
        true
    }

    /// Turns each old Convert button (from one format to another) into a
    /// Convert to button for its target, keeping its label, icon and size.
    /// A group keeps one button per target.
    fn use_convert_to(&mut self) -> bool {
        let mut changed = false;
        for group in self.tabs.iter_mut().flat_map(|t| t.groups.iter_mut()) {
            let mut targets = Vec::new();
            let mut items = Vec::new();
            for mut item in std::mem::take(&mut group.items) {
                let action = serde_json::from_str::<Action>(&item.command).ok();
                let to = match action {
                    Some(Action::Transform(TransformOp::Convert { to, .. })) => {
                        changed = true;
                        item.command = actions::command_key(&convert_to(to));
                        Some(to)
                    }
                    Some(Action::Transform(TransformOp::ConvertTo { to, from: None })) => Some(to),
                    _ => None,
                };
                if let Some(to) = to {
                    if targets.contains(&to) {
                        continue;
                    }
                    targets.push(to);
                }
                items.push(item);
            }
            group.items = items;
        }
        changed
    }

    /// Adds a built-in tab after the built-in tab `after`. A layout without
    /// that tab, or that has the new one already, is left alone.
    fn add_default_tab(&mut self, tab_id: &str, after: &str) -> bool {
        let is = |name: &Name, id: &str| name.id.as_deref() == Some(id);
        if self.tabs.iter().any(|t| is(&t.name, tab_id)) {
            return false;
        }
        let Some(at) = self.tabs.iter().position(|t| is(&t.name, after)) else {
            return false;
        };
        let Some(tab) = Self::default()
            .tabs
            .into_iter()
            .find(|t| is(&t.name, tab_id))
        else {
            return false;
        };
        self.tabs.insert(at + 1, tab);
        true
    }

    fn add_default_group(&mut self, tab_id: &str, group_id: &str) -> bool {
        let is = |name: &Name, id: &str| name.id.as_deref() == Some(id);
        let Some(group) = Self::default()
            .tabs
            .into_iter()
            .flat_map(|t| t.groups)
            .find(|g| is(&g.name, group_id))
        else {
            return false;
        };
        let Some(tab) = self.tabs.iter_mut().find(|t| is(&t.name, tab_id)) else {
            return false;
        };
        if tab.groups.iter().any(|g| is(&g.name, group_id)) {
            return false;
        }
        tab.groups.push(group);
        true
    }

    /// Removes the button at `tab`, `group`, `item`.
    pub fn remove(&mut self, tab: usize, group: usize, item: usize) {
        if let Some(items) = self
            .tabs
            .get_mut(tab)
            .and_then(|t| t.groups.get_mut(group))
            .map(|g| &mut g.items)
            && item < items.len()
        {
            items.remove(item);
        }
    }
}

fn group(id: &str, items: Vec<(Action, Size)>) -> Group {
    Group {
        name: Name::builtin(id),
        items: items.iter().map(|(a, s)| Item::new(a, *s)).collect(),
    }
}

fn convert_to(to: DataFormat) -> Action {
    Action::Transform(TransformOp::ConvertTo { to, from: None })
}

/// The groups that were on Home until 2.1 and are first on Edit now.
const EDIT_GROUPS_FROM_HOME: [&str; 4] = [
    "toolbar-group-clipboard",
    "toolbar-group-history",
    "toolbar-group-search",
    "toolbar-group-tabs",
];

/// The Home tab as Ettin Edit 1.7 to 2.0.2 laid it out.
fn home_2_0() -> Tab {
    use Action::*;
    use Size::{Large as L, Small as S};
    tab(
        "toolbar-tab-home",
        vec![
            group(
                "toolbar-group-file",
                vec![
                    (NewTab, L),
                    (Open, L),
                    (Save, L),
                    (SaveAs, S),
                    (SaveAll, S),
                    (Print, S),
                ],
            ),
            group(
                "toolbar-group-clipboard",
                vec![(Paste, L), (Cut, S), (Copy, S), (SelectAll, S)],
            ),
            group("toolbar-group-history", vec![(Undo, S), (Redo, S)]),
            group(
                "toolbar-group-find",
                vec![
                    (Find, L),
                    (Replace, L),
                    (FindInFiles, S),
                    (GoToLine, S),
                    (ToggleBookmark, S),
                ],
            ),
            group(
                "toolbar-group-tabs",
                vec![(CloseTab, S), (CloseAll, S), (TabList, S)],
            ),
            group(
                "toolbar-group-help",
                vec![
                    (UserManual, L),
                    (WebManual, S),
                    (CheckForUpdates, S),
                    (About, S),
                ],
            ),
        ],
    )
}

fn tab(id: &str, groups: Vec<Group>) -> Tab {
    Tab {
        name: Name::builtin(id),
        visible: true,
        groups,
    }
}

impl Default for Layout {
    fn default() -> Self {
        use Action::*;
        use Size::{Large as L, Small as S};
        Self {
            version: LAYOUT_VERSION,
            tabs: vec![
                tab(
                    "toolbar-tab-home",
                    vec![
                        group(
                            "toolbar-group-file",
                            vec![(NewTab, S), (Open, S), (Save, S)],
                        ),
                        group(
                            "toolbar-group-transform",
                            vec![
                                (TransformDialog(DialogKind::FilterLines { keep: true }), L),
                                (TransformDialog(DialogKind::Pipe), L),
                                (ToolbarMenu(actions::ToolbarMenu::Format), L),
                                (ToolbarMenu(actions::ToolbarMenu::ConvertTo), L),
                            ],
                        ),
                        group(
                            "toolbar-group-recipes",
                            vec![
                                (ToolbarMenu(actions::ToolbarMenu::Recipes), L),
                                (ToggleRecipeRecording, S),
                                (RunLastRecipe, S),
                            ],
                        ),
                        group(
                            "toolbar-group-find",
                            vec![(Find, S), (Replace, S), (CommandPalette, S)],
                        ),
                        group(
                            "toolbar-group-quick",
                            vec![
                                (ToolbarMenu(actions::ToolbarMenu::Case), S),
                                (
                                    SortLines {
                                        kind: SortKind::Lexical,
                                        desc: false,
                                    },
                                    S,
                                ),
                                (RemoveDuplicateLines, S),
                            ],
                        ),
                    ],
                ),
                tab(
                    "toolbar-tab-edit",
                    vec![
                        group(
                            "toolbar-group-clipboard",
                            vec![(Paste, L), (Cut, S), (Copy, S), (SelectAll, S)],
                        ),
                        group("toolbar-group-history", vec![(Undo, S), (Redo, S)]),
                        group(
                            "toolbar-group-search",
                            vec![(FindInFiles, S), (GoToLine, S), (ToggleBookmark, S)],
                        ),
                        group(
                            "toolbar-group-tabs",
                            vec![(CloseTab, S), (CloseAll, S), (TabList, S)],
                        ),
                        group(
                            "toolbar-group-lines",
                            vec![
                                (Duplicate, S),
                                (DeleteLines, S),
                                (JoinLines, S),
                                (MoveLinesUp, S),
                                (MoveLinesDown, S),
                                (InsertBlankBelow, S),
                            ],
                        ),
                        group(
                            "toolbar-group-sort",
                            vec![
                                (
                                    SortLines {
                                        kind: SortKind::Lexical,
                                        desc: false,
                                    },
                                    S,
                                ),
                                (
                                    SortLines {
                                        kind: SortKind::Lexical,
                                        desc: true,
                                    },
                                    S,
                                ),
                                (RemoveDuplicateLines, S),
                            ],
                        ),
                        group(
                            "toolbar-group-case",
                            vec![
                                (ConvertCase(CaseKind::Upper), S),
                                (ConvertCase(CaseKind::Lower), S),
                                (ConvertCase(CaseKind::Title), S),
                            ],
                        ),
                        group(
                            "toolbar-group-comment",
                            vec![(ToggleLineComment, L), (ToggleBlockComment, L)],
                        ),
                        group(
                            "toolbar-group-blanks",
                            vec![
                                (Trim(TrimKind::Trailing), S),
                                (TabsToSpaces, S),
                                (SpacesToTabs { all: false }, S),
                            ],
                        ),
                        group(
                            "toolbar-group-selection",
                            vec![
                                (SelectNextOccurrence, S),
                                (SelectAllOccurrences, S),
                                (ColumnEditor, S),
                                (ToggleColumnMode, S),
                            ],
                        ),
                    ],
                ),
                tab(
                    "toolbar-tab-transform",
                    vec![
                        group(
                            "toolbar-group-recipes",
                            vec![
                                (Recipes, L),
                                (ToggleRecipeRecording, S),
                                (OpenRecipesFolder, S),
                            ],
                        ),
                        group(
                            "toolbar-group-command",
                            vec![(TransformDialog(DialogKind::Pipe), L)],
                        ),
                        group(
                            "toolbar-group-filter",
                            vec![
                                (TransformDialog(DialogKind::FilterLines { keep: true }), S),
                                (TransformDialog(DialogKind::FilterLines { keep: false }), S),
                                (Transform(TransformOp::CountLines), S),
                                (TransformDialog(DialogKind::AffixLines), S),
                                (TransformDialog(DialogKind::NumberLines), S),
                                (TransformDialog(DialogKind::Reflow), S),
                            ],
                        ),
                        group(
                            "toolbar-group-identifier-case",
                            vec![
                                (ConvertCase(CaseKind::Camel), S),
                                (ConvertCase(CaseKind::Snake), S),
                                (ConvertCase(CaseKind::Kebab), S),
                                (ConvertCase(CaseKind::Constant), S),
                                (ConvertCase(CaseKind::Pascal), S),
                            ],
                        ),
                        group(
                            "toolbar-group-convert",
                            vec![
                                (convert_to(DataFormat::Json), S),
                                (convert_to(DataFormat::Yaml), S),
                                (convert_to(DataFormat::Toml), S),
                                (convert_to(DataFormat::Xml), S),
                                (convert_to(DataFormat::Csv), S),
                                (convert_to(DataFormat::Markdown), S),
                            ],
                        ),
                        group(
                            "toolbar-group-encode",
                            vec![
                                (Transform(TransformOp::Hash(HashKind::Sha256)), S),
                                (Transform(TransformOp::Hash(HashKind::Md5)), S),
                                (Transform(TransformOp::JwtDecode), S),
                                (Transform(TransformOp::HexEncode), S),
                                (Transform(TransformOp::HexDecode), S),
                            ],
                        ),
                    ],
                ),
                tab(
                    "toolbar-tab-view",
                    vec![
                        group(
                            "toolbar-group-show",
                            vec![
                                (ToggleWordWrap, S),
                                (ToggleLineNumbers, S),
                                (ToggleCurrentLine, S),
                                (ToggleWhitespace, S),
                                (ToggleEol, S),
                                (ToggleAllChars, S),
                                (ToggleIndentGuides, S),
                            ],
                        ),
                        group(
                            "toolbar-group-zoom",
                            vec![(ZoomIn, S), (ZoomOut, S), (ZoomReset, S)],
                        ),
                        group(
                            "toolbar-group-folding",
                            vec![
                                (FoldAll, S),
                                (UnfoldAll, S),
                                (FoldCurrent, S),
                                (UnfoldCurrent, S),
                            ],
                        ),
                        group(
                            "toolbar-group-panels",
                            vec![
                                (ToggleFunctionList, S),
                                (ToggleDocMap, S),
                                (ToggleFolderPanel, S),
                                (ToggleCharPanel, S),
                                (ToggleHexView, S),
                                (ToggleMarkdownPreview, S),
                                (ToggleViewer, S),
                            ],
                        ),
                        group(
                            "toolbar-group-window",
                            vec![
                                (ToggleDistractionFree, L),
                                (MoveActiveToOtherView, S),
                                (CloneActiveToOtherView, S),
                                (CommandPalette, S),
                            ],
                        ),
                        group(
                            "toolbar-group-customise",
                            vec![(Preferences, S), (ShortcutMapper, S), (CustomiseToolbar, S)],
                        ),
                    ],
                ),
                tab(
                    "toolbar-tab-tools",
                    vec![
                        group(
                            "toolbar-group-compare",
                            vec![
                                (CompareTabs, L),
                                (CompareToSaved, S),
                                (CompareToClipboard, S),
                                (NextDifference, S),
                                (PrevDifference, S),
                                (CloseComparison, S),
                            ],
                        ),
                        group(
                            "toolbar-group-json",
                            vec![
                                (Json(JsonOp::Format), L),
                                (Json(JsonOp::Minify), S),
                                (Json(JsonOp::Validate), S),
                                (ToggleJsonTree, S),
                            ],
                        ),
                        group(
                            "toolbar-group-xml",
                            vec![
                                (Xml(XmlOp::PrettyPrint), L),
                                (Xml(XmlOp::CheckSyntax), S),
                                (Xml(XmlOp::ValidateSchema), S),
                                (ToggleXPathPanel, S),
                            ],
                        ),
                        group(
                            "toolbar-group-data",
                            vec![
                                (ToggleCsvQuery, L),
                                (Mime(MimeOp::Base64Encode), S),
                                (Mime(MimeOp::Base64Decode), S),
                                (Mime(MimeOp::UrlDecode), S),
                            ],
                        ),
                        group(
                            "toolbar-group-macros",
                            vec![
                                (ToggleMacroRecording, L),
                                (PlayMacro, S),
                                (RunMacroMultiple, S),
                                (SaveMacro, S),
                            ],
                        ),
                    ],
                ),
            ],
        }
    }
}

// -------------------------------------------------------------------------
// Icons

/// Phosphor icons by name, like `floppy-disk`.
fn icon_table() -> &'static HashMap<String, &'static str> {
    static TABLE: OnceLock<HashMap<String, &'static str>> = OnceLock::new();
    TABLE.get_or_init(|| {
        ph::ICONS
            .iter()
            .map(|(name, glyph)| (icon_name(name), *glyph))
            .collect()
    })
}

/// `FLOPPY_DISK` as users write it: `floppy-disk`.
fn icon_name(constant: &str) -> String {
    constant.to_ascii_lowercase().replace('_', "-")
}

/// The glyph of a Phosphor icon name (`floppy-disk`, `FLOPPY_DISK` and
/// `floppy_disk` all work).
pub fn glyph(name: &str) -> Option<&'static str> {
    icon_table()
        .get(&name.trim().to_ascii_lowercase().replace('_', "-"))
        .copied()
}

/// Every icon name, sorted, for the icon picker.
pub fn icon_names() -> Vec<(String, &'static str)> {
    let mut list: Vec<(String, &'static str)> =
        icon_table().iter().map(|(n, g)| (n.clone(), *g)).collect();
    list.sort();
    list
}

/// The icon for commands that have none of their own.
pub const GENERIC_ICON: &str = ph::LIGHTNING;
/// The icon for plugin commands whose plugin gave none.
pub const PLUGIN_ICON: &str = ph::PUZZLE_PIECE;

/// The icons of the Table commands.
fn table_icon(cmd: crate::table_ui::TableCmd) -> &'static str {
    use crate::table_ui::TableCmd::*;
    match cmd {
        OpenAsTable => ph::FILE_XLS,
        ShowAsTable => ph::TABLE,
        ShowAsText => ph::TEXT_ALIGN_LEFT,
        ImportOptions => ph::SLIDERS_HORIZONTAL,
        Refresh => ph::ARROWS_CLOCKWISE,
        RenameColumn => ph::PENCIL_SIMPLE,
        ChangeType => ph::TEXT_T,
        ChooseColumns => ph::COLUMNS,
        RemoveColumn => ph::X,
        DuplicateColumn => ph::COPY,
        MoveLeft => ph::ARROW_LEFT,
        MoveRight => ph::ARROW_RIGHT,
        ReplaceValues => ph::SWAP,
        Text(_) => ph::TEXT_AA,
        Filter => ph::FUNNEL,
        SortAscending => ph::SORT_ASCENDING,
        SortDescending => ph::SORT_DESCENDING,
        Sort => ph::ARROWS_DOWN_UP,
        RemoveDuplicates => ph::LIST_DASHES,
        RemoveEmptyRows => ph::ROWS,
        RemoveRow => ph::MINUS_SQUARE,
        Explode => ph::TREE_STRUCTURE,
        Flatten => ph::COLUMNS_PLUS_RIGHT,
        EditCell => ph::CURSOR_TEXT,
        ColumnStats => ph::CHART_BAR,
        Export => ph::EXPORT,
        SaveAsRecipe => ph::COOKING_POT,
    }
}

/// The icon a command shows unless the user or a plugin picked another.
pub fn default_icon(action: &Action) -> &'static str {
    use Action::*;
    match action {
        Table(cmd) => table_icon(*cmd),
        NewTab => ph::FILE_PLUS,
        Open | OpenPath(_) => ph::FOLDER_OPEN,
        Save => ph::FLOPPY_DISK,
        SaveAs => ph::FLOPPY_DISK_BACK,
        SaveAll => ph::FILES,
        CloseTab | CloseTabAt(_) => ph::X,
        CloseAll => ph::X_SQUARE,
        CloseOthers => ph::X_CIRCLE,
        Quit => ph::SIGN_OUT,
        NextTab => ph::CARET_RIGHT,
        PrevTab => ph::CARET_LEFT,
        TabList => ph::TABS,
        MoveActiveToOtherView | MoveToOtherView(..) => ph::SQUARE_SPLIT_HORIZONTAL,
        CloneActiveToOtherView | CloneToOtherView(..) => ph::COLUMNS,
        FocusOtherView => ph::ARROWS_LEFT_RIGHT,
        ZoomIn => ph::MAGNIFYING_GLASS_PLUS,
        ZoomOut => ph::MAGNIFYING_GLASS_MINUS,
        ZoomReset => ph::ARROWS_IN_SIMPLE,
        ToggleWordWrap => ph::ARROW_BEND_DOWN_LEFT,
        ToggleLineNumbers => ph::LIST_NUMBERS,
        ToggleCurrentLine => ph::HIGHLIGHTER,
        SetTheme(_) | OpenThemesFolder | ReloadThemes | RestoreThemes | StyleConfigurator => {
            ph::PALETTE
        }
        SetLanguage(_) | DefineLanguage | NewLanguage | OpenLanguagesFolder | ReloadLanguages => {
            ph::CODE
        }
        OpenApiFolder => ph::LIST_MAGNIFYING_GLASS,
        SetLineEnding(_) => ph::KEY_RETURN,
        ClearRecent => ph::BROOM,
        About => ph::INFO,
        Welcome => ph::HAND_WAVING,
        UserManual | LanguageGuide | PluginGuide => ph::BOOK_OPEN,
        WebManual => ph::GLOBE,
        CheckForUpdates | ToggleUpdateCheck => ph::DOWNLOAD,
        Print => ph::PRINTER,
        ExportHtml => ph::FILE_HTML,
        ReloadFromDisk | IgnoreDiskChange => ph::ARROWS_CLOCKWISE,
        RenameFile => ph::PENCIL_SIMPLE,
        MoveToTrash => ph::TRASH,
        OpenContainingFolder => ph::FOLDER_NOTCH_OPEN,
        OpenTerminalHere => ph::TERMINAL_WINDOW,
        Summary => ph::INFO,
        TogglePin(_) | TogglePinLanguage(_) => ph::PUSH_PIN,
        ConvertEncoding(_) | ReopenWithEncoding(_) => ph::TRANSLATE,
        Find | FindAllInDoc => ph::MAGNIFYING_GLASS,
        Replace | ReplaceOne | ReplaceAll => ph::SWAP,
        FindNext | FindSelectedNext => ph::ARROW_DOWN,
        FindPrev | FindSelectedPrev => ph::ARROW_UP,
        FindAllInTabs => ph::BINOCULARS,
        FindInFiles => ph::FOLDERS,
        SelectAllMatches | SelectAllOccurrences => ph::SELECTION_ALL,
        MarkAll { .. } => ph::HIGHLIGHTER_CIRCLE,
        ClearMarks => ph::ERASER,
        CloseFindBar => ph::X,
        GoToLine => ph::ARROW_LINE_DOWN,
        ToggleBookmark => ph::BOOKMARK_SIMPLE,
        NextBookmark => ph::CARET_DOUBLE_DOWN,
        PrevBookmark => ph::CARET_DOUBLE_UP,
        ClearBookmarks | InverseBookmarks => ph::BOOKMARKS,
        CutBookmarkedLines | CopyBookmarkedLines => ph::BOOKMARKS,
        RemoveBookmarkedLines | RemoveUnbookmarkedLines => ph::BOOKMARKS,
        Undo => ph::ARROW_U_UP_LEFT,
        Redo => ph::ARROW_U_UP_RIGHT,
        Cut => ph::SCISSORS,
        Copy => ph::COPY,
        Paste => ph::CLIPBOARD_TEXT,
        SelectAll => ph::SELECTION,
        Duplicate => ph::COPY_SIMPLE,
        DeleteLines => ph::BACKSPACE,
        MoveLinesUp => ph::ARROW_FAT_UP,
        MoveLinesDown => ph::ARROW_FAT_DOWN,
        JoinLines => ph::ARROWS_IN_LINE_VERTICAL,
        SplitLines => ph::ARROWS_OUT_LINE_VERTICAL,
        InsertBlankAbove => ph::ROWS_PLUS_TOP,
        InsertBlankBelow => ph::ROWS_PLUS_BOTTOM,
        SortLines { desc: false, .. } => ph::SORT_ASCENDING,
        SortLines { desc: true, .. } => ph::SORT_DESCENDING,
        ReverseLines => ph::ARROWS_DOWN_UP,
        RemoveDuplicateLines | RemoveConsecutiveDuplicates => ph::LIST_DASHES,
        RemoveEmptyLines { .. } => ph::ROWS,
        Trim(_) => ph::TEXT_OUTDENT,
        EolToSpace => ph::TEXT_ALIGN_JUSTIFY,
        TabsToSpaces | SpacesToTabs { .. } => ph::TEXT_INDENT,
        ConvertCase(CaseKind::Upper) => ph::TEXT_AA,
        ConvertCase(CaseKind::Lower) => ph::TEXT_T,
        ConvertCase(
            CaseKind::Camel
            | CaseKind::Pascal
            | CaseKind::Snake
            | CaseKind::Kebab
            | CaseKind::Constant,
        ) => ph::CODE_SIMPLE,
        ConvertCase(_) => ph::TEXT_A_UNDERLINE,
        ToggleLineComment => ph::CHAT_CENTERED_TEXT,
        ToggleBlockComment => ph::CODE_BLOCK,
        InsertDateTime { .. } => ph::CALENDAR_BLANK,
        SelectNextOccurrence => ph::SELECTION_PLUS,
        CompleteWord => ph::TEXTBOX,
        ShowParameterHint => ph::BRACKETS_ROUND,
        ColumnEditor => ph::TEXT_COLUMNS,
        ToggleColumnMode => ph::SELECTION,
        ToggleReadOnly => ph::LOCK_SIMPLE,
        FoldAll | FoldCurrent | FoldLevel(_) => ph::MINUS_SQUARE,
        UnfoldAll | UnfoldCurrent => ph::PLUS_SQUARE,
        ToggleWhitespace => ph::DOTS_THREE,
        ToggleEol => ph::PARAGRAPH,
        ToggleInvisible => ph::EYE,
        ToggleAllChars => ph::TEXT_T,
        ToggleIndentGuides => ph::LINE_VERTICAL,
        ToggleEdge => ph::RULER,
        ToggleAutoClose => ph::BRACKETS_CURLY,
        ToggleSmartIndent => ph::TEXT_INDENT,
        ToggleUseSpaces => ph::ARROWS_HORIZONTAL,
        ToggleCompletion | ToggleLanguageCompletion => ph::TEXTBOX,
        ToggleParameterHints => ph::BRACKETS_ROUND,
        ToggleSingleInstance => ph::APP_WINDOW,
        ToggleRememberUnsaved => ph::CLOCK_COUNTER_CLOCKWISE,
        ToggleAutoReload => ph::ARROWS_CLOCKWISE,
        Mime(_) => ph::ENVELOPE_SIMPLE,
        Json(JsonOp::Validate) => ph::CHECK_CIRCLE,
        Json(JsonOp::Minify) => ph::ARROWS_IN_SIMPLE,
        Json(_) => ph::BRACKETS_CURLY,
        Xml(XmlOp::CheckSyntax | XmlOp::ValidateSchema | XmlOp::ChooseSchema) => ph::SEAL_CHECK,
        Xml(XmlOp::XslTransform) => ph::FLOW_ARROW,
        Xml(_) => ph::BRACKETS_ANGLE,
        ToggleJsonTree => ph::TREE_VIEW,
        TransformDialog(DialogKind::Pipe) | Transform(TransformOp::Pipe { .. }) => ph::TERMINAL,
        TransformDialog(DialogKind::FilterLines { keep: true }) => ph::FUNNEL,
        TransformDialog(DialogKind::FilterLines { keep: false }) => ph::FUNNEL_X,
        Transform(TransformOp::FilterLines { .. }) => ph::FUNNEL,
        Transform(TransformOp::CountLines) => ph::HASH,
        TransformDialog(DialogKind::AffixLines) | Transform(TransformOp::AffixLines { .. }) => {
            ph::BRACKETS_SQUARE
        }
        TransformDialog(DialogKind::NumberLines) | Transform(TransformOp::NumberLines { .. }) => {
            ph::LIST_NUMBERS
        }
        TransformDialog(DialogKind::Reflow) | Transform(TransformOp::Reflow { .. }) => {
            ph::TEXT_ALIGN_LEFT
        }
        TransformDialog(DialogKind::Field(kind)) => field_icon(Some(*kind)),
        Transform(TransformOp::Field(op)) => field_icon(op.kind()),
        Transform(TransformOp::Convert { .. } | TransformOp::ConvertTo { .. }) => {
            ph::ARROWS_LEFT_RIGHT
        }
        SetReadAs(_) => ph::EYEGLASSES,
        Transform(TransformOp::Hash(_)) => ph::FINGERPRINT,
        Transform(TransformOp::HexEncode | TransformOp::HexDecode) => ph::BINARY,
        Transform(TransformOp::JwtDecode) => ph::KEY,
        ToggleCsvQuery | RunCsvQuery => ph::DATABASE,
        CopyCsvResults | CsvResultsToNewTab => ph::TABLE,
        ToggleXPathPanel | CopyXPath => ph::PATH,
        ToggleCloseTags => ph::BRACKETS_ANGLE,
        ToggleXmlCheckOnSave => ph::SEAL_CHECK,
        CompareTabs | CompareWith(_) | CompareSelections | ShowComparison => ph::GIT_DIFF,
        CompareToSaved => ph::FLOPPY_DISK,
        CompareToClipboard => ph::CLIPBOARD,
        CompareToGitHead => ph::GIT_BRANCH,
        NextDifference => ph::ARROW_SQUARE_DOWN,
        PrevDifference => ph::ARROW_SQUARE_UP,
        CloseComparison => ph::X_SQUARE,
        ExportComparePatch => ph::EXPORT,
        ToggleCompareOption(_) => ph::FUNNEL,
        ToggleMacroRecording => ph::RECORD,
        Recipes => ph::CHEF_HAT,
        RunRecipe(_) => ph::PLAY_CIRCLE,
        RunRecipeOnAllTabs(_) => ph::STACK,
        ToggleRecipeRecording => ph::RECORD,
        OpenRecipesFolder => ph::FOLDER_OPEN,
        RunLastRecipe => ph::ARROW_CLOCKWISE,
        PlayMacro | PlaySavedMacro(_) => ph::PLAY,
        RunMacroMultiple => ph::REPEAT,
        SaveMacro => ph::FLOPPY_DISK,
        SaveMacroAsRecipe => ph::CHEF_HAT,
        DeleteSavedMacro(_) => ph::TRASH,
        PluginCommand { .. } | PluginTransform { .. } => PLUGIN_ICON,
        NewPlugin => ph::FILE_PLUS,
        ToggleMarkdownPreview => ph::MARKDOWN_LOGO,
        ToggleViewer => ph::SIDEBAR_SIMPLE,
        ManagePlugins | ReloadPlugins | InstallSamplePlugins => ph::PUZZLE_PIECE,
        ShowPluginLog => ph::SCROLL,
        OpenPluginsFolder => ph::FOLDER_OPEN,
        Preferences => ph::GEAR_SIX,
        ExportSettings => ph::EXPORT,
        ImportSettings => ph::DOWNLOAD_SIMPLE,
        OpenSettingsFolder => ph::FOLDER_OPEN,
        ShortcutMapper => ph::KEYBOARD,
        CommandPalette => ph::COMMAND,
        ToggleFunctionList => ph::LIST_BULLETS,
        ToggleDocMap => ph::MAP_TRIFOLD,
        ToggleHexView => ph::BINARY,
        ToggleCharPanel => ph::TEXT_AA,
        ToggleFolderPanel | OpenFolderAsWorkspace => ph::TREE_STRUCTURE,
        CloseWorkspace => ph::FOLDER_MINUS,
        ToggleDistractionFree => ph::CORNERS_OUT,
        CustomiseToolbar => ph::TOOLBOX,
        ToggleToolbar => ph::SQUARES_FOUR,
        CollapseToolbar => ph::CARET_UP,
        ToggleSimplifiedToolbar => ph::ROWS,
        ToolbarMenu(m) => match m {
            actions::ToolbarMenu::Format => ph::BRACKETS_CURLY,
            actions::ToolbarMenu::ConvertTo => ph::ARROWS_LEFT_RIGHT,
            actions::ToolbarMenu::Recipes => ph::CHEF_HAT,
            actions::ToolbarMenu::Case => ph::TEXT_AA,
        },
        ToggleMenuBar => ph::LIST,
        SelectTab(_) | SelectTabInView(..) | CloseTabInView(..) => GENERIC_ICON,
    }
}

/// A menu label as a button label: without the "…" that says a dialog opens.
/// A shorter toolbar label for a command whose menu label is long.
pub fn short_label(action: &Action) -> Option<String> {
    match action {
        Action::TransformDialog(DialogKind::Pipe) => Some(t!("toolbar-filter-command")),
        Action::TransformDialog(DialogKind::FilterLines { keep: true }) => {
            Some(t!("toolbar-keep-matching"))
        }
        Action::SortLines {
            kind: SortKind::Lexical,
            desc: false,
        } => Some(t!("sort-lines")),
        Action::RemoveDuplicateLines => Some(t!("toolbar-remove-duplicates")),
        Action::ToolbarMenu(menu) => Some(menu.label()),
        Action::Transform(TransformOp::ConvertTo { to, .. }) => Some(t!(
            "toolbar-convert-to",
            format = match to {
                DataFormat::Markdown => t!("convert-markdown-table"),
                f => f.name().to_owned(),
            }
        )),
        _ => None,
    }
}

pub fn button_label(label: &str) -> String {
    label
        .trim_end_matches('…')
        .trim_end_matches("...")
        .trim_end()
        .to_owned()
}

/// The icon of a Columns and Fields command.
fn field_icon(kind: Option<crate::tools::fields::FieldKind>) -> &'static str {
    use crate::tools::fields::FieldKind;
    match kind {
        Some(FieldKind::Extract) => ph::MAGNIFYING_GLASS_PLUS,
        Some(FieldKind::Align) => ph::ALIGN_LEFT,
        Some(FieldKind::Select) => ph::COLUMNS,
        Some(FieldKind::SortBy) => ph::SORT_ASCENDING,
        Some(FieldKind::Split) => ph::ARROWS_SPLIT,
        Some(FieldKind::Join) => ph::ARROWS_MERGE,
        None => ph::QUOTES,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_layout_reads_back() {
        let layout = Layout::default();
        let json = serde_json::to_string(&layout).unwrap();
        let back: Layout = serde_json::from_str(&json).unwrap();
        assert_eq!(back, layout);
    }

    #[test]
    fn default_commands_have_their_own_icons() {
        for tab in Layout::default().tabs {
            for group in tab.groups {
                assert!(!group.items.is_empty());
                for item in group.items {
                    let action = item.action().expect(&item.command);
                    assert_ne!(default_icon(&action), GENERIC_ICON, "{}", item.command);
                }
            }
        }
    }

    #[test]
    fn finds_icons_by_name() {
        assert_eq!(glyph("floppy-disk"), Some(ph::FLOPPY_DISK));
        assert_eq!(glyph("FLOPPY_DISK"), Some(ph::FLOPPY_DISK));
        assert_eq!(glyph(" Star "), Some(ph::STAR));
        assert_eq!(glyph("no-such-icon"), None);
        assert!(icon_names().len() > 1000);
    }

    #[test]
    fn button_labels_drop_the_ellipsis() {
        assert_eq!(button_label("Open…"), "Open");
        assert_eq!(button_label("Find..."), "Find");
        assert_eq!(button_label("Save"), "Save");
    }

    /// The default layout as Ettin Edit 2.0.2 had it.
    fn layout_2_0() -> Layout {
        let mut layout = Layout::default();
        layout.tabs[0] = home_2_0();
        layout.tabs[1].groups.retain(|g| {
            !g.name
                .id
                .as_deref()
                .is_some_and(|id| EDIT_GROUPS_FROM_HOME.contains(&id))
        });
        layout
    }

    fn group_ids(tab: &Tab) -> Vec<&str> {
        tab.groups
            .iter()
            .map(|g| g.name.id.as_deref().unwrap_or(""))
            .collect()
    }

    #[test]
    fn home_is_transform_first() {
        let layout = Layout::default();
        assert_eq!(
            group_ids(&layout.tabs[0]),
            [
                "toolbar-group-file",
                "toolbar-group-transform",
                "toolbar-group-recipes",
                "toolbar-group-find",
                "toolbar-group-quick"
            ]
        );
        // Help is under ? beside the tab names, not on a tab.
        assert!(
            layout
                .tabs
                .iter()
                .all(|t| !group_ids(t).contains(&"toolbar-group-help"))
        );
        // Clipboard, Undo and Tabs are first on Edit.
        assert_eq!(group_ids(&layout.tabs[1])[..4], EDIT_GROUPS_FROM_HOME[..]);
    }

    #[test]
    fn an_untouched_2_0_toolbar_gets_the_new_home() {
        let mut old = layout_2_0();
        old.version = 5;
        assert!(old.upgrade());
        assert_eq!(old, Layout::default());
        assert!(!old.upgrade());
    }

    /// The default layout of an older version, without the buttons in `new`.
    fn layout_without(version: u32, new: &[Action]) -> Layout {
        let mut layout = Layout::default();
        for g in layout.tabs.iter_mut().flat_map(|t| t.groups.iter_mut()) {
            g.items
                .retain(|i| i.action().is_none_or(|a| !new.contains(&a)));
        }
        layout.version = version;
        layout
    }

    #[test]
    fn a_2_2_toolbar_gets_the_markdown_preview_button() {
        let mut old = layout_without(6, &[Action::ToggleMarkdownPreview, Action::ToggleViewer]);
        assert!(old.upgrade());
        assert_eq!(old, Layout::default());
        // Once there, or removed after, it isn't added again.
        assert!(!old.upgrade());
    }

    #[test]
    fn a_2_8_toolbar_gets_the_toggle_viewer_button() {
        let mut old = layout_without(7, &[Action::ToggleViewer]);
        assert!(old.upgrade());
        assert_eq!(old, Layout::default());
        let mut removed = layout_without(LAYOUT_VERSION, &[Action::ToggleViewer]);
        assert!(!removed.upgrade());
    }

    #[test]
    fn a_customised_home_is_kept() {
        let mut old = layout_2_0();
        old.version = 5;
        old.tabs[0].groups.remove(1); // no Clipboard group
        let before = old.clone();
        assert!(!old.upgrade());
        assert_eq!(old.version, LAYOUT_VERSION);
        assert_eq!(old.tabs, before.tabs);
        // The same for a layout from before 1.7 without the Help group.
        let mut older = layout_2_0();
        older.version = 1;
        older.tabs[0]
            .groups
            .retain(|g| g.name.id.as_deref() != Some("toolbar-group-help"));
        let home = older.tabs[0].clone();
        older.upgrade();
        assert_eq!(older.tabs[0], home);
        // A layout without the built-in Home tab is left alone.
        let mut mine: Layout =
            serde_json::from_str(r#"{"tabs":[{"name":{"text":"Mine"}}]}"#).unwrap();
        assert!(!mine.upgrade());
        assert_eq!(mine.tabs.len(), 1);
        assert!(mine.tabs[0].groups.is_empty());
    }

    #[test]
    fn older_layouts_get_the_transform_tab() {
        let is = |t: &Tab, id: &str| t.name.id.as_deref() == Some(id);
        let mut old = Layout {
            version: 2,
            ..layout_2_0()
        };
        old.tabs.retain(|t| !is(t, "toolbar-tab-transform"));
        old.tabs[1].visible = false; // a customisation the upgrade must keep
        let mut upgraded = old.clone();
        assert!(upgraded.upgrade());
        assert_eq!(upgraded.tabs.len(), old.tabs.len() + 1);
        assert!(is(&upgraded.tabs[1], "toolbar-tab-edit") && !upgraded.tabs[1].visible);
        assert!(is(&upgraded.tabs[2], "toolbar-tab-transform"));
        assert!(!upgraded.upgrade());
        // Without the built-in Edit tab, no Transform tab is added.
        let mut mine = old.clone();
        mine.tabs.retain(|t| !is(t, "toolbar-tab-edit"));
        mine.version = 2;
        let tabs = mine.tabs.len();
        mine.upgrade();
        assert_eq!(mine.tabs.len(), tabs);
    }

    #[test]
    fn older_layouts_get_the_recipes_group_first() {
        let is = |name: &Name, id: &str| name.id.as_deref() == Some(id);
        let mut old = Layout {
            version: 3,
            ..layout_2_0()
        };
        let transform = old
            .tabs
            .iter()
            .position(|t| is(&t.name, "toolbar-tab-transform"))
            .unwrap();
        old.tabs[transform]
            .groups
            .retain(|g| !is(&g.name, "toolbar-group-recipes"));
        let mut upgraded = old.clone();
        assert!(upgraded.upgrade());
        let groups = &upgraded.tabs[transform].groups;
        assert_eq!(groups.len(), old.tabs[transform].groups.len() + 1);
        assert!(is(&groups[0].name, "toolbar-group-recipes"));
        assert!(!upgraded.upgrade());
    }

    #[test]
    fn older_layouts_get_convert_to_buttons() {
        let old_convert = |from, to| {
            Item::new(
                &Action::Transform(TransformOp::Convert { from, to }),
                Size::Small,
            )
        };
        let mut labelled = old_convert(DataFormat::Csv, DataFormat::Markdown);
        labelled.label = Some("Table".into());
        let mut old = Layout {
            version: 4,
            tabs: vec![Tab {
                name: Name::user("Mine"),
                visible: true,
                groups: vec![Group {
                    name: Name::user("G"),
                    items: vec![
                        old_convert(DataFormat::Json, DataFormat::Yaml),
                        Item::new(&Action::Save, Size::Large),
                        old_convert(DataFormat::Toml, DataFormat::Yaml),
                        labelled,
                    ],
                }],
            }],
        };
        assert!(old.upgrade());
        let items = &old.tabs[0].groups[0].items;
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].action(), Some(convert_to(DataFormat::Yaml)));
        assert_eq!(items[1].action(), Some(Action::Save));
        assert_eq!(items[2].action(), Some(convert_to(DataFormat::Markdown)));
        assert_eq!(items[2].label.as_deref(), Some("Table"));
        assert!(!old.upgrade());
    }

    #[test]
    fn older_files_without_optional_fields_load() {
        let text = r#"{"tabs":[{"name":{"text":"Mine"},"groups":[{"name":{"text":"G"},
            "items":[{"command":"\"Save\""}]}]}]}"#;
        let layout: Layout = serde_json::from_str(text).unwrap();
        let tab = &layout.tabs[0];
        assert!(tab.visible);
        assert_eq!(tab.name.show(), "Mine");
        assert_eq!(tab.groups[0].items[0].size, Size::Small);
        assert_eq!(tab.groups[0].items[0].action(), Some(Action::Save));
    }
}
