//! Ettin Edit: a modern, cross-platform text editor.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[macro_use]
mod i18n;
mod a11y;
mod actions;
mod app;
mod bytes;
mod char_panel;
mod cli;
mod compare;
mod compare_ui;
mod csv_query;
mod dialog;
mod document;
mod editor;
mod encoding;
mod fields_ui;
mod file_ui;
mod folder_ui;
mod fonts;
mod function_list;
mod function_list_ui;
mod hex;
mod hex_ui;
mod highlight;
mod indent;
mod instance;
mod lang_api;
mod lang_dialog;
mod macros;
mod manual;
mod menu;
mod palette_ui;
mod plugin_transform_ui;
mod plugins;
mod prefs_ui;
mod print;
mod raise;
mod recipe_ui;
mod recipes;
mod ribbon;
mod ribbon_dialog;
mod ribbon_ui;
mod search;
mod search_ui;
mod self_update;
mod session;
mod settings;
mod settings_sync;
#[cfg(windows)]
mod shell_menu;
mod shortcut_ui;
mod startup_window;
mod style_ui;
mod suggest;
mod system;
mod table;
mod table_ui;
mod text_tools_ui;
mod theme;
mod theme_simple;
mod tools;
mod tools_ui;
mod transform_ui;
mod transforms;
mod update;
mod user_lang;
mod watch;

use std::path::PathBuf;

/// A file or folder from the command line. Explorer's "Open with Ettin Edit"
/// on the empty space of a drive passes `"C:\"`, which Windows' rules for
/// splitting a command line read as `C:"`; no Windows path ends in a quote.
fn arg_path(arg: std::ffi::OsString) -> PathBuf {
    if cfg!(windows)
        && let Some(s) = arg.to_str()
        && let Some(root) = s.strip_suffix('"')
    {
        return PathBuf::from(format!("{root}\\"));
    }
    PathBuf::from(arg)
}

fn main() -> eframe::Result {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if let Some(code) = cli::run(&args) {
        std::process::exit(code);
    }
    let mut multi_instance = false;
    let mut files: Vec<PathBuf> = Vec::new();
    for arg in args {
        if arg == "--multi-instance" || arg == "-multiInst" {
            multi_instance = true;
        } else {
            files.push(arg_path(arg));
        }
    }

    settings::migrate_old_config();
    self_update::exe_path();
    self_update::clean_up();

    // Hand the files to an Ettin Edit that is already running, if there is one.
    // `owner` is the window that keeps the session and backups.
    let mut owner = true;
    if let Some(dir) = settings::config_dir() {
        let single = settings::Settings::load().single_instance && !multi_instance;
        if single {
            if instance::send_to_running(&dir, &files) {
                return Ok(());
            }
        } else if instance::is_running(&dir) {
            owner = false;
        }
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Ettin Edit")
            .with_app_id("ettin-edit")
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([480.0, 320.0])
            .with_drag_and_drop(true)
            .with_icon(std::sync::Arc::new(
                eframe::icon_data::from_png_bytes(include_bytes!(
                    "../assets/icons/ettin-edit-256.png"
                ))
                .expect("bundled icon is a valid PNG"),
            )),
        // A window saved maximized is maximized by `startup_window`, which
        // avoids a flicker on Windows (issue #30).
        window_builder: Some(Box::new(startup_window::take_maximized)),
        ..Default::default()
    };

    let result = eframe::run_native(
        "Ettin Edit",
        options,
        Box::new(move |cc| Ok(Box::new(app::EttinApp::new(cc, files, owner)))),
    );
    // Restart after an update, or run the Windows installer.
    self_update::run_after_exit();
    result
}
