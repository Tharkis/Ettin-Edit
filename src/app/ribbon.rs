//! The toolbar's link to the rest of the app: which commands it can show,
//! their labels, icons and state, and what its buttons and dialog ask for.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use egui::{Frame, Margin, Ui};

use super::EttinApp;
use super::convert::Effort;
use super::menus::MenuModel;
use crate::actions::{self, Action, ToolbarMenu};
use crate::encoding::{TextEncoding, legacy_groups};
use crate::highlight::PLAIN_TEXT;
use crate::menu::MenuEntry;
use crate::ribbon::{self, Layout};
use crate::ribbon_dialog::{CommandEntry, CustomiseDialog, DialogEvent};
use crate::ribbon_ui::{BarEvent, Button, GroupView, IconImage, RibbonBar, TabView};
use crate::settings::ToolbarMode;
use crate::tools::transform::TransformOp;

/// Seconds the list of commands is kept before it is built again (plugins
/// add commands while they run; the language can change).
const CACHE_SECONDS: f64 = 1.0;

/// The toolbar's state in the app.
pub struct Toolbar {
    pub layout: Layout,
    pub bar: RibbonBar,
    pub dialog: CustomiseDialog,
    /// Every command it can show, by command key, and when it was built.
    cache: Option<(f64, Vec<(Action, CommandEntry)>)>,
    /// Plugin PNG icons by file; `None` for one that couldn't be read.
    images: HashMap<PathBuf, Option<egui::TextureHandle>>,
    /// The Table tab showed last frame (it's picked when it appears).
    table_shown: bool,
}

use crate::ribbon_ui::CONTEXT_TAB as TABLE_TAB;

impl Toolbar {
    pub fn load() -> (Self, Option<String>) {
        let (layout, error) = Layout::load();
        (
            Self {
                layout,
                bar: RibbonBar::default(),
                dialog: CustomiseDialog::default(),
                cache: None,
                table_shown: false,
                images: HashMap::new(),
            },
            error,
        )
    }

    /// Builds the command list again on next use.
    pub fn refresh(&mut self) {
        self.cache = None;
    }
}

/// A plugin icon: a Phosphor name, or a PNG file in the plugin's folder.
fn plugin_icon(
    images: &mut HashMap<PathBuf, Option<egui::TextureHandle>>,
    ctx: &egui::Context,
    dir: &Path,
    icon: &str,
) -> Option<IconImage> {
    if !icon.to_ascii_lowercase().ends_with(".png") {
        return ribbon::glyph(icon).map(IconImage::Glyph);
    }
    let path = dir.join(icon);
    images
        .entry(path.clone())
        .or_insert_with(|| {
            let bytes = std::fs::read(&path).ok()?;
            let image = eframe::icon_data::from_png_bytes(&bytes).ok()?;
            let size = [image.width as usize, image.height as usize];
            Some(ctx.load_texture(
                format!("plugin-icon:{}", path.display()),
                egui::ColorImage::from_rgba_unmultiplied(size, &image.rgba),
                egui::TextureOptions::LINEAR,
            ))
        })
        .clone()
        .map(IconImage::Texture)
}

impl EttinApp {
    /// Every command the toolbar can show: the command palette's, plus
    /// themes, languages and encodings from the menus.
    fn toolbar_commands(&mut self, ctx: &egui::Context) -> &[(Action, CommandEntry)] {
        let now = ctx.input(|i| i.time);
        let fresh = self
            .toolbar
            .cache
            .as_ref()
            .is_some_and(|(at, _)| now - at < CACHE_SECONDS && *at <= now);
        if !fresh {
            let list = self.build_toolbar_commands(ctx);
            self.toolbar.cache = Some((now, list));
        }
        &self.toolbar.cache.as_ref().expect("just built").1
    }

    fn build_toolbar_commands(&mut self, ctx: &egui::Context) -> Vec<(Action, CommandEntry)> {
        let mut list: Vec<(Action, String)> = self
            .command_catalog(ctx)
            .into_iter()
            .map(|c| (c.action, c.path))
            .collect();
        let theme = format!("{} › {}", t!("menu-view"), t!("menu-theme"));
        for t in &self.themes {
            list.push((
                Action::SetTheme(t.name.clone()),
                format!("{theme} › {}", t.name),
            ));
        }
        let language = t!("menu-language");
        for l in self.pinned_languages() {
            let path = format!("{language} › {} › {l}", t!("toolbar-pinned-languages"));
            list.push((Action::SetLanguage(l), path));
        }
        for l in self.recent_languages() {
            let path = format!("{language} › {} › {l}", t!("recent"));
            list.push((Action::SetLanguage(l), path));
        }
        for l in &self.languages {
            let path = if l == PLAIN_TEXT {
                format!("{language} › {l}")
            } else {
                let letter = l.chars().next().unwrap_or(' ').to_ascii_uppercase();
                format!("{language} › {letter} › {l}")
            };
            list.push((Action::SetLanguage(l.clone()), path));
        }
        for menu in ToolbarMenu::ALL {
            list.push((
                Action::ToolbarMenu(menu),
                format!("{} › {}", t!("toolbar-menus"), menu.label()),
            ));
        }
        let encoding = t!("menu-encoding");
        // (menu path below the Encoding menu, encoding name)
        let mut encodings: Vec<(String, String)> = TextEncoding::UNICODE
            .iter()
            .map(|e| (e.name(), e.name()))
            .collect();
        for (group, names) in legacy_groups() {
            for (label, enc) in names {
                encodings.push((
                    format!("{} › {label}", crate::i18n::tr(group)),
                    TextEncoding::Legacy(enc).name(),
                ));
            }
        }
        for (shown, name) in &encodings {
            list.push((
                Action::ConvertEncoding(name.clone()),
                format!("{encoding} › {} › {shown}", t!("encoding-save-as")),
            ));
        }
        for (shown, name) in &encodings {
            list.push((
                Action::ReopenWithEncoding(name.clone()),
                format!("{encoding} › {} › {shown}", t!("reopen-with")),
            ));
        }
        let plugins: Vec<(String, String, PathBuf, Option<String>)> = self
            .plugins
            .plugins
            .iter()
            .flat_map(|p| {
                p.commands
                    .iter()
                    .map(|c| (p.id.clone(), c.id.clone(), p.dir.clone(), c.icon.clone()))
            })
            .collect();
        list.into_iter()
            .map(|(action, path)| {
                let label = ribbon::short_label(&action).unwrap_or_else(|| {
                    ribbon::button_label(path.rsplit(" › ").next().unwrap_or(&path))
                });
                let icon = match &action {
                    Action::PluginCommand { plugin, command } => plugins
                        .iter()
                        .find(|(p, c, _, _)| p == plugin && c == command)
                        .and_then(|(_, _, dir, icon)| {
                            plugin_icon(&mut self.toolbar.images, ctx, dir, icon.as_deref()?)
                        }),
                    _ => None,
                }
                .unwrap_or(IconImage::Glyph(ribbon::default_icon(&action)));
                let entry = CommandEntry {
                    key: actions::command_key(&action),
                    path,
                    label,
                    icon,
                };
                (action, entry)
            })
            .collect()
    }

    /// Whether a command can run now, and whether it is turned on (for
    /// commands that turn something on or off).
    pub(super) fn command_state(&self, action: &Action) -> (bool, Option<bool>) {
        let s = &self.settings;
        let doc = self.docs.get(self.active);
        let editor = doc.map(|d| &d.editor);
        let saved = doc.is_some_and(|d| d.path.is_some());
        let compare = self.compare.is_some();
        let recording = self.recorder.is_recording();
        let has_macro = !self.recorder.current.is_empty();
        let on = |b: bool| (true, Some(b));
        let table = self.table_tab();
        match action {
            Action::Undo if table.is_some() => (table.is_some_and(|t| t.can_undo()), None),
            Action::Redo if table.is_some() => (table.is_some_and(|t| t.can_redo()), None),
            Action::Cut | Action::Copy if table.is_some() => (true, None),
            Action::Table(cmd) if cmd.needs_table() => (
                table.is_some() || doc.is_some_and(|d| d.binary.is_none() && !d.welcome),
                None,
            ),
            Action::Undo => (editor.is_some_and(|e| e.buffer.can_undo()), None),
            Action::Redo => (editor.is_some_and(|e| e.buffer.can_redo()), None),
            Action::Cut | Action::Copy => {
                (editor.is_some_and(|e| e.selections.has_selection()), None)
            }
            Action::ReloadFromDisk
            | Action::RenameFile
            | Action::MoveToTrash
            | Action::OpenContainingFolder
            | Action::CompareToSaved
            | Action::CompareToGitHead => (saved, None),
            Action::ReopenWithEncoding(_) => (saved, None),
            Action::NextDifference
            | Action::PrevDifference
            | Action::ShowComparison
            | Action::ExportComparePatch
            | Action::CloseComparison => (compare, None),
            Action::CopyCsvResults | Action::CsvResultsToNewTab => {
                (self.csv.result.is_some(), None)
            }
            Action::PlayMacro | Action::RunMacroMultiple | Action::SaveMacro => {
                (!recording && has_macro, None)
            }
            Action::PlaySavedMacro(_) => (!recording, None),
            Action::FocusOtherView => (self.is_split(), None),
            Action::CloseWorkspace => (s.workspace.is_some(), None),
            Action::ToggleMacroRecording => on(recording),
            Action::ToggleRecipeRecording => on(self.recipe_recording.is_some()),
            Action::Recipes => on(self.recipe_window.open),
            Action::ToggleWordWrap => on(s.word_wrap),
            Action::ToggleLineNumbers => on(s.show_line_numbers),
            Action::ToggleCurrentLine => on(s.highlight_current_line),
            Action::ToggleWhitespace => on(s.show_whitespace),
            Action::ToggleEol => on(s.show_eol),
            Action::ToggleInvisible => on(s.show_invisible),
            Action::ToggleAllChars => on(self.all_chars_shown()),
            Action::ToggleColumnMode => on(self.column_mode),
            Action::ToggleCharPanel => on(s.char_panel),
            Action::ToggleHexView => on(self.hex_shown()),
            Action::ToggleMarkdownPreview => on(self.markdown_preview.shown),
            Action::ToggleViewer => match self.suited_viewer_open() {
                Some(open) => on(open),
                None => (false, None),
            },
            Action::ToggleIndentGuides => on(s.indent_guides),
            Action::ToggleEdge => on(s.show_edge),
            Action::ToggleFunctionList => on(s.function_list),
            Action::ToggleDocMap => on(s.doc_map),
            Action::ToggleFolderPanel => on(s.folder_panel),
            Action::ToggleDistractionFree => on(self.distraction_free),
            Action::ToggleAutoClose => on(s.auto_close),
            Action::ToggleSmartIndent => on(s.smart_indent),
            Action::ToggleUseSpaces => on(self.doc_indent(self.active).use_spaces),
            Action::ToggleCompletion => on(s.word_completion),
            Action::ToggleLanguageCompletion => on(s.language_completion),
            Action::ToggleParameterHints => on(s.parameter_hints),
            Action::ToggleSingleInstance => on(s.single_instance),
            Action::ToggleRememberUnsaved => on(s.remember_unsaved),
            Action::ToggleAutoReload => on(s.auto_reload),
            Action::ToggleUpdateCheck => on(s.check_updates),
            Action::ToggleCloseTags => on(s.close_tags),
            Action::ToggleXmlCheckOnSave => on(s.xml_check_on_save),
            Action::ToggleJsonTree => on(self.json_tree.open),
            Action::ToggleCsvQuery => on(self.csv.open),
            Action::ToggleXPathPanel => on(self.xpath.open),
            Action::ToggleReadOnly => on(editor.is_some_and(|e| e.buffer.read_only)),
            Action::ToggleCompareOption(opt) => on(s.compare.get(*opt)),
            Action::ToggleToolbar => on(s.show_toolbar),
            Action::ToggleSimplifiedToolbar => on(s.toolbar_mode == ToolbarMode::Simplified),
            Action::RunLastRecipe => (self.last_recipe().is_some(), None),
            Action::SaveMacroAsRecipe => (
                !recording && has_macro && self.macro_recipe_block.is_none(),
                None,
            ),
            Action::ToggleMenuBar => on(s.show_menu_bar),
            Action::SetTheme(name) => on(self
                .themes
                .get(self.theme_idx)
                .is_some_and(|t| &t.name == name)),
            Action::SetLanguage(name) => on(doc.is_some_and(|d| &d.syntax == name)),
            Action::Transform(TransformOp::ConvertTo { to, from }) => match from {
                Some(f) => (f != to, None),
                None => (
                    doc.is_some() && self.convert_source(Effort::Toolbar).allows(*to),
                    None,
                ),
            },
            Action::SetReadAs(f) => on(doc.is_some_and(|d| self.read_as.get(&d.id) == f.as_ref())),
            _ => (true, None),
        }
    }

    /// The visible tabs, with each button's label, icon and state. Buttons
    /// for commands that aren't available (a plugin that isn't running) are
    /// left out.
    fn toolbar_views(&mut self, ctx: &egui::Context, m: &mut MenuModel) -> Vec<TabView> {
        self.toolbar_commands(ctx);
        let layout = self.toolbar.layout.clone();
        let commands = &self.toolbar.cache.as_ref().expect("built above").1;
        let by_key: HashMap<&str, &(Action, CommandEntry)> =
            commands.iter().map(|c| (c.1.key.as_str(), c)).collect();
        let all_shortcuts = actions::all_shortcuts();
        let plugin_shortcuts = self.plugins.shortcuts();
        let mut views = Vec::new();
        for (t, tab) in layout.tabs.iter().enumerate().filter(|(_, t)| t.visible) {
            let mut groups = Vec::new();
            for (g, group) in tab.groups.iter().enumerate() {
                let mut buttons = Vec::new();
                for (i, item) in group.items.iter().enumerate() {
                    let Some((action, entry)) = by_key.get(item.command.as_str()) else {
                        continue;
                    };
                    let (enabled, checked) = self.command_state(action);
                    let menu = match action {
                        Action::ToolbarMenu(which) => Some(self.toolbar_menu(m, *which)),
                        _ => None,
                    };
                    let shortcut = actions::effective_shortcut(action, None)
                        .or_else(|| {
                            all_shortcuts
                                .iter()
                                .chain(plugin_shortcuts.iter())
                                .find(|(_, a)| a == action)
                                .map(|(s, _)| *s)
                        })
                        .map(|s| ctx.format_shortcut(&s));
                    let mut tooltip = match &shortcut {
                        Some(s) => format!("{} ({s})", entry.path),
                        None => entry.path.clone(),
                    };
                    if *action == Action::ToggleViewer && !enabled {
                        tooltip = format!("{tooltip}\n{}", t!("toggle-viewer-none"));
                    }
                    let icon = match item.icon.as_deref().and_then(ribbon::glyph) {
                        Some(g) => IconImage::Glyph(g),
                        None => entry.icon.clone(),
                    };
                    buttons.push(Button {
                        action: action.clone(),
                        label: item.label.clone().unwrap_or_else(|| entry.label.clone()),
                        icon,
                        tooltip,
                        shortcut,
                        enabled,
                        checked,
                        size: item.size,
                        place: (t, g, i),
                        menu,
                    });
                }
                if !buttons.is_empty() {
                    groups.push(GroupView {
                        name: group.name.show(),
                        buttons,
                    });
                }
            }
            views.push(TabView {
                index: t,
                name: tab.name.show(),
                groups,
            });
        }
        let shown = self.table_shown(self.active);
        if shown {
            if !self.toolbar.table_shown {
                self.toolbar.bar.selected = TABLE_TAB;
            }
            views.push(self.table_ribbon_tab(ctx));
        }
        self.toolbar.table_shown = shown;
        views
    }

    /// The Table tab of the ribbon, shown while the active tab shows a table.
    fn table_ribbon_tab(&self, ctx: &egui::Context) -> TabView {
        use crate::ribbon::Size::{Large, Small};
        use crate::table_ui::TableCmd as C;
        let groups: [(&str, &[(C, ribbon::Size)]); 4] = [
            (
                "table-group-data",
                &[
                    (C::ShowAsText, Large),
                    (C::ImportOptions, Small),
                    (C::Refresh, Small),
                ],
            ),
            (
                "table-menu-columns",
                &[
                    (C::RenameColumn, Small),
                    (C::ChangeType, Small),
                    (C::ChooseColumns, Small),
                    (C::ReplaceValues, Small),
                    (C::RemoveColumn, Small),
                    (C::DuplicateColumn, Small),
                    (C::Flatten, Small),
                ],
            ),
            (
                "table-menu-rows",
                &[
                    (C::Filter, Large),
                    (C::Sort, Large),
                    (C::RemoveDuplicates, Small),
                    (C::RemoveEmptyRows, Small),
                    (C::Explode, Small),
                    (C::ColumnStats, Small),
                ],
            ),
            (
                "table-group-output",
                &[(C::Export, Large), (C::SaveAsRecipe, Large)],
            ),
        ];
        let workbook = self.docs.get(self.active).is_some_and(|d| d.workbook);
        let views = groups
            .iter()
            .enumerate()
            .map(|(g, (name, cmds))| GroupView {
                name: crate::i18n::tr(name),
                buttons: cmds
                    .iter()
                    .enumerate()
                    .filter(|(_, (cmd, _))| !(workbook && *cmd == C::ShowAsText))
                    .map(|(i, (cmd, size))| {
                        let action = Action::Table(*cmd);
                        let shortcut = actions::effective_shortcut(&action, None)
                            .map(|s| ctx.format_shortcut(&s));
                        let label = cmd.label();
                        let tooltip = match &shortcut {
                            Some(s) => format!("{label} ({s})"),
                            None => label.clone(),
                        };
                        Button {
                            icon: IconImage::Glyph(ribbon::default_icon(&action)),
                            label,
                            tooltip,
                            shortcut,
                            enabled: true,
                            checked: None,
                            size: *size,
                            place: (TABLE_TAB, g, i),
                            menu: None,
                            action,
                        }
                    })
                    .collect(),
            })
            .collect();
        TabView {
            index: TABLE_TAB,
            name: crate::i18n::tr("menu-table"),
            groups: views,
        }
    }

    /// Draws the toolbar under the menu bar.
    pub(super) fn toolbar_panel(&mut self, ui: &mut Ui) {
        if !self.settings.show_toolbar {
            return;
        }
        let palette = self.palette();
        let ctx = ui.ctx().clone();
        let mut m = MenuModel::new(&ctx);
        let views = self.toolbar_views(&ctx, &mut m);
        let help = self.help_menu(&mut m);
        let collapsed = self.settings.toolbar_collapsed;
        let simplified = self.settings.toolbar_mode == ToolbarMode::Simplified;
        let mut events = Vec::new();
        self.toolbar.bar.menu_bar_shown = self.settings.show_menu_bar;
        egui::Panel::top("toolbar")
            .frame(Frame::new().fill(palette.ribbon_bg).inner_margin(Margin {
                left: 6,
                right: 6,
                top: 0,
                bottom: if collapsed { 2 } else { 4 },
            }))
            .show_separator_line(false)
            .show(ui, |ui| {
                events = self
                    .toolbar
                    .bar
                    .ui(ui, &views, &help, collapsed, simplified, &palette);
            });
        for event in events {
            match event {
                BarEvent::Run(action) => self.pending.push(action),
                BarEvent::Menu(id) => self.pending.extend(m.action(id)),
                BarEvent::ToggleMode => self.pending.push(Action::ToggleSimplifiedToolbar),
                BarEvent::Remove(TABLE_TAB, ..) => {}
                BarEvent::Remove(t, g, i) => {
                    self.toolbar.layout.remove(t, g, i);
                    self.save_toolbar();
                }
                BarEvent::Customise => self.pending.push(Action::CustomiseToolbar),
                BarEvent::ToggleCollapsed => self.pending.push(Action::CollapseToolbar),
                BarEvent::Hide => self.pending.push(Action::ToggleToolbar),
                BarEvent::ToggleMenuBar => self.pending.push(Action::ToggleMenuBar),
            }
        }
    }

    /// The menu a drop-down toolbar button opens.
    fn toolbar_menu(&self, m: &mut MenuModel, which: ToolbarMenu) -> Vec<MenuEntry> {
        use crate::transforms::{self, GroupId};
        match which {
            ToolbarMenu::Format => {
                let group = transforms::group(GroupId::JsonXml);
                group
                    .entries
                    .iter()
                    .filter_map(|e| match e {
                        transforms::Entry::Item { label, action, .. } => {
                            Some(m.item_named(label, label, true, action.clone()))
                        }
                        transforms::Entry::Heading(h) => Some(MenuEntry::Heading(h.clone())),
                        _ => None,
                    })
                    .collect()
            }
            ToolbarMenu::ConvertTo => self.convert_menu(m),
            ToolbarMenu::Recipes => self.recipes_menu(m),
            ToolbarMenu::Case => {
                let group = transforms::group(GroupId::Case);
                group
                    .entries
                    .iter()
                    .map(|e| match e {
                        transforms::Entry::Item { label, action, .. } => {
                            m.item_named(label, label, true, action.clone())
                        }
                        _ => MenuEntry::Separator,
                    })
                    .collect()
            }
        }
    }

    /// The ? button's menu at the right of the toolbar's tab names.
    fn help_menu(&self, m: &mut MenuModel) -> Vec<MenuEntry> {
        vec![
            m.item_named(&t!("welcome"), &t!("welcome"), true, Action::Welcome),
            m.item_named(
                &t!("user-manual"),
                &t!("user-manual"),
                true,
                Action::UserManual,
            ),
            m.item_named(
                &t!("user-manual-web"),
                &t!("user-manual-web"),
                true,
                Action::WebManual,
            ),
            MenuEntry::Separator,
            m.item_named(
                &t!("check-for-updates"),
                &t!("check-for-updates"),
                true,
                Action::CheckForUpdates,
            ),
            MenuEntry::Separator,
            m.item_named(
                &t!("about-ettin-edit"),
                &t!("about-ettin-edit"),
                true,
                Action::About,
            ),
        ]
    }

    fn save_toolbar(&mut self) {
        if let Err(e) = self.toolbar.layout.save() {
            self.errors.push(e);
        }
    }

    /// The Customise Toolbar dialog, while it is open.
    pub(super) fn toolbar_dialog(&mut self, ctx: &egui::Context) {
        if !self.toolbar.dialog.open {
            return;
        }
        let palette = self.palette();
        self.toolbar_commands(ctx);
        let commands: Vec<CommandEntry> = self
            .toolbar
            .cache
            .as_ref()
            .map(|(_, list)| {
                list.iter()
                    .map(|(_, e)| CommandEntry {
                        key: e.key.clone(),
                        path: e.path.clone(),
                        label: e.label.clone(),
                        icon: e.icon.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        for event in self.toolbar.dialog.ui(ctx, &commands, &palette) {
            match event {
                DialogEvent::Save(layout) => {
                    self.toolbar.layout = layout;
                    self.settings.show_toolbar = true;
                    self.save_toolbar();
                }
            }
        }
    }

    /// Runs the toolbar's own commands.
    pub(super) fn run_toolbar(&mut self, action: &Action) {
        match action {
            Action::CustomiseToolbar => {
                self.toolbar.refresh();
                let layout = self.toolbar.layout.clone();
                self.toolbar.dialog.show(&layout);
            }
            Action::ToggleToolbar => self.settings.show_toolbar = !self.settings.show_toolbar,
            Action::ToggleSimplifiedToolbar => {
                self.settings.toolbar_mode = match self.settings.toolbar_mode {
                    ToolbarMode::Full => ToolbarMode::Simplified,
                    ToolbarMode::Simplified => ToolbarMode::Full,
                };
                self.settings.show_toolbar = true;
            }
            Action::CollapseToolbar => {
                if self.settings.show_toolbar {
                    self.settings.toolbar_collapsed = !self.settings.toolbar_collapsed;
                } else {
                    self.settings.show_toolbar = true;
                    self.settings.toolbar_collapsed = false;
                }
            }
            _ => {}
        }
    }
}
