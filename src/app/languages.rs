//! The Language menu's commands for user-defined languages, and the pinned and
//! recent languages at the top of the pickers.

use egui::{Align, Layout, RichText, ScrollArea, Ui, Vec2};
use egui_phosphor::regular as ph;

use super::EttinApp;
use crate::actions::Action;
use crate::highlight::languages_dir;
use crate::system;
use crate::theme::Palette;

/// Width of the status bar's language picker.
const PICKER_W: f32 = 260.0;

/// The pinned languages to show, in the order they were pinned. A language
/// that isn't there now is left out, but stays pinned for when it comes back.
fn pinned_shown(pinned: &[String], languages: &[String]) -> Vec<String> {
    pinned
        .iter()
        .filter(|p| languages.contains(p))
        .cloned()
        .collect()
}

/// Pins a language after the others, or unpins it.
fn toggle_pinned(pinned: &mut Vec<String>, name: &str) {
    if pinned.iter().any(|p| p == name) {
        pinned.retain(|p| p != name);
    } else {
        pinned.push(name.to_owned());
    }
}

/// How many recent languages are kept.
const RECENT_LANGUAGES: usize = 5;

/// Puts a language first in the recent ones.
fn push_recent(recent: &mut Vec<String>, name: &str) {
    recent.retain(|r| r != name);
    recent.insert(0, name.to_owned());
    recent.truncate(RECENT_LANGUAGES);
}

/// The recent languages to show: those that are there now and aren't shown
/// as pinned already.
fn recent_shown(recent: &[String], pinned: &[String], languages: &[String]) -> Vec<String> {
    recent
        .iter()
        .filter(|r| languages.contains(r) && !pinned.contains(r))
        .cloned()
        .collect()
}

impl EttinApp {
    /// The pinned languages that exist, in the order they were pinned.
    pub(super) fn pinned_languages(&self) -> Vec<String> {
        pinned_shown(&self.settings.pinned_languages, &self.languages)
    }

    pub(super) fn is_language_pinned(&self, name: &str) -> bool {
        self.settings.pinned_languages.iter().any(|p| p == name)
    }

    /// Pins a language to the top of the pickers, or unpins it.
    pub(super) fn toggle_pin_language(&mut self, name: &str) {
        toggle_pinned(&mut self.settings.pinned_languages, name);
        self.toolbar.refresh();
    }

    /// The recent languages that exist and aren't pinned, newest first.
    pub(super) fn recent_languages(&self) -> Vec<String> {
        let s = &self.settings;
        recent_shown(&s.recent_languages, &s.pinned_languages, &self.languages)
    }

    /// Notes a language set by the user, a formatter or a paste.
    pub(super) fn remember_language(&mut self, name: &str) {
        push_recent(&mut self.settings.recent_languages, name);
        self.toolbar.refresh();
    }

    /// The status bar's language list: the pinned ones, the recent ones,
    /// then all of them, each with a button that pins it.
    pub(super) fn language_picker(&mut self, ui: &mut Ui, current: &str, palette: &Palette) {
        ui.set_width(PICKER_W);
        ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
            let pinned = self.pinned_languages();
            for name in &pinned {
                self.language_row(ui, name, current, palette);
            }
            if !pinned.is_empty() {
                ui.separator();
            }
            let recent = self.recent_languages();
            if !recent.is_empty() {
                ui.label(RichText::new(t!("recent")).small().weak());
                for name in &recent {
                    self.language_row(ui, name, current, palette);
                }
                ui.separator();
            }
            for name in self.languages.clone() {
                self.language_row(ui, &name, current, palette);
            }
        });
    }

    /// One language in the status bar's list. The pin button leaves the list
    /// open; picking the language closes it.
    fn language_row(&mut self, ui: &mut Ui, name: &str, current: &str, palette: &Palette) {
        let pinned = self.is_language_pinned(name);
        let size = Vec2::new(ui.available_width(), ui.spacing().interact_size.y);
        ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
            let color = if pinned {
                palette.accent
            } else {
                palette.text_dim
            };
            let pin = ui.add(egui::Button::new(RichText::new(ph::PUSH_PIN).color(color)));
            let label = t!("pin-language", language = name.to_owned());
            if crate::a11y::toggle(pin, pinned, &label).clicked() {
                self.pending
                    .push(Action::TogglePinLanguage(name.to_owned()));
            }
            ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
                let action = Action::SetLanguage(name.to_owned());
                let mut button = egui::Button::new(name).selected(name == current);
                if let Some(sc) = crate::actions::shortcut_label(ui.ctx(), &action) {
                    button = button.shortcut_text(sc);
                }
                if ui.add(button.truncate()).clicked() {
                    self.pending.push(action);
                    ui.close();
                }
            });
        });
    }

    /// Reads the grammars again, including the languages folder.
    pub(super) fn reload_languages(&mut self) {
        let errors = self.highlighter.reload(languages_dir().as_deref());
        self.errors.extend(errors);
        let (apis, errors) = crate::lang_api::ApiLibrary::load(
            crate::lang_api::api_dir().as_deref(),
            self.highlighter.grammar_words.clone(),
        );
        self.apis = apis;
        self.errors.extend(errors);
        self.languages = self.highlighter.language_names();
        // Highlighting caches belong to the old grammars; reloading the themes drops them.
        self.reload_themes();
        for doc in &mut self.docs {
            if !self.languages.contains(&doc.syntax) {
                doc.syntax = crate::highlight::PLAIN_TEXT.to_owned();
            }
        }
    }

    /// Opens the folder of the user's keyword and function lists, making it
    /// with a commented example the first time.
    pub(super) fn open_api_folder(&mut self) {
        let Some(dir) = crate::lang_api::api_dir() else {
            return;
        };
        let example = dir.join("example.json.txt");
        let result = std::fs::create_dir_all(&dir)
            .and_then(|_| {
                if example.exists() {
                    Ok(())
                } else {
                    std::fs::write(&example, crate::lang_api::API_TEMPLATE)
                }
            })
            .map_err(|e| {
                t!(
                    "make-folder-failed",
                    path = dir.display().to_string(),
                    error = e.to_string()
                )
            })
            .and_then(|_| system::open_folder(&dir));
        if let Err(e) = result {
            self.errors.push(e);
        }
    }

    pub(super) fn open_languages_folder(&mut self) {
        let Some(dir) = languages_dir() else {
            return;
        };
        let result = std::fs::create_dir_all(&dir)
            .map_err(|e| {
                t!(
                    "make-folder-failed",
                    path = dir.display().to_string(),
                    error = e.to_string()
                )
            })
            .and_then(|_| system::open_folder(&dir));
        if let Err(e) = result {
            self.errors.push(e);
        }
    }

    /// Acts on what Define Language did.
    pub(super) fn lang_events(&mut self, events: Vec<crate::lang_dialog::LangEvent>) {
        use crate::lang_dialog::LangEvent;
        for event in events {
            match event {
                LangEvent::Saved { path, name } => {
                    self.reload_languages();
                    // Tabs with the language's extensions pick it up.
                    for i in 0..self.docs.len() {
                        let doc = &self.docs[i];
                        if doc.syntax == crate::highlight::PLAIN_TEXT
                            && let Some(p) = doc.path.clone()
                        {
                            let detected = self.highlighter.detect(Some(&p), "");
                            if detected == name {
                                self.docs[i].syntax = detected;
                            }
                        }
                    }
                    self.notice = Some(crate::text_tools_ui::Notice {
                        text: t!(
                            "language-saved",
                            name = name,
                            path = path.display().to_string()
                        ),
                        error: false,
                        since: None,
                        jump: None,
                        open: None,
                    });
                }
                LangEvent::OpenJson(path) => self.open_path(&path, true),
                LangEvent::NewJson => self.new_language(),
            }
        }
    }

    /// Starts a new language from the template, in the languages folder.
    pub(super) fn new_language(&mut self) {
        let Some(dir) = languages_dir() else {
            return;
        };
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.errors.push(t!(
                "make-folder-failed",
                path = dir.display().to_string(),
                error = e.to_string()
            ));
            return;
        }
        let path = (1..)
            .map(|n| {
                let name = if n == 1 {
                    "my-language.lang.json".to_owned()
                } else {
                    format!("my-language-{n}.lang.json")
                };
                dir.join(name)
            })
            .find(|p| !p.exists())
            .expect("an unused name");
        if let Err(e) = std::fs::write(&path, crate::user_lang::UDL_TEMPLATE) {
            self.errors.push(t!(
                "write-failed",
                path = path.display().to_string(),
                error = e.to_string()
            ));
            return;
        }
        self.open_path(&path, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn pinned_languages_keep_their_order() {
        let languages = names(&["CSV", "JSON", "Plain Text", "XML"]);
        let mut pinned = Vec::new();
        for name in ["XML", "Plain Text", "CSV"] {
            toggle_pinned(&mut pinned, name);
        }
        let shown = pinned_shown(&pinned, &languages);
        assert_eq!(shown, names(&["XML", "Plain Text", "CSV"]));

        toggle_pinned(&mut pinned, "Plain Text");
        assert_eq!(pinned, names(&["XML", "CSV"]));
        // Pinned again, it goes last.
        toggle_pinned(&mut pinned, "Plain Text");
        assert_eq!(pinned, names(&["XML", "CSV", "Plain Text"]));
    }

    #[test]
    fn recent_languages_are_newest_first() {
        let mut recent = Vec::new();
        for name in ["A", "B", "C", "D", "E", "F"] {
            push_recent(&mut recent, name);
        }
        assert_eq!(recent, names(&["F", "E", "D", "C", "B"]));
        push_recent(&mut recent, "D");
        assert_eq!(recent, names(&["D", "F", "E", "C", "B"]));
        // Pinned languages and ones that are gone aren't shown.
        let languages = names(&["B", "C", "D", "E"]);
        let shown = recent_shown(&recent, &names(&["E"]), &languages);
        assert_eq!(shown, names(&["D", "C", "B"]));
    }

    #[test]
    fn a_pinned_language_that_is_gone_stays_pinned() {
        let mut pinned = names(&["My Language", "JSON"]);
        let languages = names(&["JSON", "XML"]);
        assert_eq!(pinned_shown(&pinned, &languages), names(&["JSON"]));
        toggle_pinned(&mut pinned, "XML");
        assert_eq!(pinned, names(&["My Language", "JSON", "XML"]));
        let languages = names(&["JSON", "My Language", "XML"]);
        assert_eq!(pinned_shown(&pinned, &languages), pinned);
    }
}
