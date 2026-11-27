//! Menus described as data, so the same menu can be drawn in more than one
//! place (the Tools menu is in the menu bar and the editor's right-click menu).

use egui::{Button, Context, InnerResponse, Popup, Response, Ui};

pub enum MenuEntry {
    Item {
        label: String,
        shortcut: Option<String>,
        enabled: bool,
        /// `Some` for an item that can be ticked.
        checked: Option<bool>,
        /// Returned by [`show`] when the item is clicked.
        id: usize,
        /// Shown when the pointer rests on it (also while it is greyed out).
        hint: Option<String>,
    },
    Separator,
    /// A dim line that says what the menu is for, as written.
    Note(String),
    /// A line of dim text that says something about the items below it.
    Heading(String),
    /// A heading with a spinner, while something is being worked out.
    Busy(String),
    Submenu {
        label: String,
        entries: Vec<MenuEntry>,
    },
}

/// Draws the entries into an open menu; returns the id of the clicked item.
pub fn show(ui: &mut Ui, entries: &[MenuEntry]) -> Option<usize> {
    let mut clicked = None;
    for entry in entries {
        match entry {
            MenuEntry::Item {
                label,
                shortcut,
                enabled,
                checked,
                id,
                hint,
            } => {
                let mut button = Button::new(label.as_str());
                if let Some(checked) = checked {
                    button = button.selected(*checked);
                }
                if let Some(shortcut) = shortcut {
                    button = button.shortcut_text(shortcut.as_str());
                }
                let mut response = ui.add_enabled(*enabled, button);
                if let Some(hint) = hint {
                    response = response
                        .on_hover_text(hint.as_str())
                        .on_disabled_hover_text(hint.as_str());
                }
                if response.clicked() {
                    clicked = Some(*id);
                }
            }
            MenuEntry::Separator => {
                ui.separator();
            }
            MenuEntry::Note(text) => {
                ui.label(egui::RichText::new(text).small().weak());
            }
            MenuEntry::Heading(text) => {
                ui.label(egui::RichText::new(text.to_uppercase()).small().weak());
            }
            MenuEntry::Busy(text) => {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(12.0));
                    ui.label(egui::RichText::new(text).weak());
                });
            }
            MenuEntry::Submenu { label, entries } => {
                if let Some(id) = ui
                    .menu_button(label.as_str(), |ui| show(ui, entries))
                    .inner
                    .flatten()
                {
                    clicked = Some(id);
                }
            }
        }
    }
    clicked
}

/// The titles of a menu bar, so it can behave like a desktop one: once one of
/// its menus is open, resting the pointer on another title opens that menu
/// instead. egui's `MenuBar` only opens a menu on a click.
#[derive(Default)]
pub struct BarTitles(Vec<Response>);

impl BarTitles {
    /// Records a title drawn with `ui.menu_button` in the bar.
    pub fn add<R>(&mut self, title: InnerResponse<R>) {
        self.0.push(title.response);
    }

    /// Call once the whole bar is drawn: switches to the menu under the
    /// pointer when another menu of the bar is open.
    pub fn follow_pointer(&self, ctx: &Context) {
        let open = |title: &Response| Popup::is_id_open(ctx, Popup::default_response_id(title));
        if !self.0.iter().any(open) {
            return;
        }
        if let Some(hovered) = self.0.iter().find(|t| t.hovered() && !open(t)) {
            Popup::open_id(ctx, Popup::default_response_id(hovered));
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::BarTitles;
    use egui::{Event, Modifiers, PointerButton, Popup, Pos2, RawInput, Response};

    /// Draws a bar with File and Edit menus for one frame of `events`.
    fn frame(ctx: &egui::Context, events: Vec<Event>) -> Vec<Response> {
        let mut titles = Vec::new();
        let input = RawInput {
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let mut bar = BarTitles::default();
            egui::MenuBar::new().ui(ui, |ui| {
                bar.add(ui.menu_button("File", |ui| ui.button("New")));
                bar.add(ui.menu_button("Edit", |ui| ui.button("Undo")));
            });
            bar.follow_pointer(ui.ctx());
            titles = bar.0;
        });
        output.textures_delta.clear();
        titles
    }

    fn open(ctx: &egui::Context, title: &Response) -> bool {
        Popup::is_id_open(ctx, Popup::default_response_id(title))
    }

    fn button(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn hovering_another_title_switches_the_open_menu() {
        let ctx = egui::Context::default();
        let titles = frame(&ctx, vec![]);
        let (file, edit) = (titles[0].rect.center(), titles[1].rect.center());

        // Resting on Edit with nothing open opens nothing.
        frame(&ctx, vec![Event::PointerMoved(edit)]);
        let titles = frame(&ctx, vec![]);
        assert!(!open(&ctx, &titles[0]) && !open(&ctx, &titles[1]));

        // Click File open, then move to Edit.
        frame(&ctx, vec![Event::PointerMoved(file), button(file, true)]);
        let titles = frame(&ctx, vec![button(file, false)]);
        assert!(open(&ctx, &titles[0]), "a click opens File");
        frame(&ctx, vec![Event::PointerMoved(edit)]);
        let titles = frame(&ctx, vec![]);
        assert!(open(&ctx, &titles[1]), "Edit follows the pointer");
        assert!(!open(&ctx, &titles[0]), "File closed");

        // And back to File.
        frame(&ctx, vec![Event::PointerMoved(file)]);
        let titles = frame(&ctx, vec![]);
        assert!(open(&ctx, &titles[0]) && !open(&ctx, &titles[1]));
    }
}
