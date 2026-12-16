//! The Windows Explorer right-click menu: "Edit with Ettin Edit" on files and
//! "Open with Ettin Edit" on folders (and a folder's empty space), which
//! opens the folder as the workspace. Turned on and off in Preferences.
//!
//! The entries go in the current user's `Software\Classes`, under the same
//! key names the installer uses, so an entry made by either one shows as on
//! in both. An installation for all users writes them in `HKEY_LOCAL_MACHINE`
//! instead; Preferences shows those but can't remove them.
//!
//! Windows 11 lists these classic entries under "Show more options"
//! (Shift+F10). Its shorter first menu only takes apps that ship as a signed
//! package with a shell extension.

use std::path::Path;
use std::sync::Mutex;

/// One kind of entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    /// "Edit with Ettin Edit" on every file.
    Files,
    /// "Open with Ettin Edit" on folders and inside them.
    Folders,
}

impl Entry {
    /// The keys under `Software\Classes`; the first is the one checked.
    fn keys(self) -> &'static [&'static str] {
        match self {
            Entry::Files => &[r"*\shell\EttinEdit"],
            Entry::Folders => &[
                r"Directory\shell\EttinEdit",
                r"Directory\Background\shell\EttinEdit",
            ],
        }
    }

    /// `%1` is the file clicked; `%V` the folder, also for a folder's
    /// background, where there is no `%1`.
    fn argument(self) -> &'static str {
        match self {
            Entry::Files => "%1",
            Entry::Folders => "%V",
        }
    }

    fn label(self) -> String {
        match self {
            Entry::Files => t!("explorer-edit-with"),
            Entry::Folders => t!("explorer-open-folder-with"),
        }
    }
}

/// Whether an entry is in the menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Off,
    /// Set for the current user. `current` is false when it starts another
    /// copy of Ettin Edit than this one.
    User {
        current: bool,
    },
    /// Set by an installation for all users.
    Machine,
}

impl State {
    pub fn is_on(&self) -> bool {
        *self != State::Off
    }
}

#[derive(Clone, Debug)]
pub struct Status {
    pub files: State,
    pub folders: State,
    /// What went wrong the last time an entry was changed.
    pub error: Option<String>,
}

impl Status {
    pub fn get(&self, entry: Entry) -> &State {
        match entry {
            Entry::Files => &self.files,
            Entry::Folders => &self.folders,
        }
    }
}

static STATUS: Mutex<Option<Status>> = Mutex::new(None);

const CLASSES: &str = r"Software\Classes";

/// The entries as last read; read now the first time.
pub fn status() -> Status {
    let mut cached = STATUS.lock().unwrap_or_else(|e| e.into_inner());
    cached.get_or_insert_with(read_status).clone()
}

/// Reads the entries again, as Preferences opens.
pub fn refresh() {
    let status = read_status();
    *STATUS.lock().unwrap_or_else(|e| e.into_inner()) = Some(status);
}

fn read_status() -> Status {
    let exe = crate::self_update::exe_path();
    let state = |entry| entry_state(entry, exe.as_deref());
    Status {
        files: state(Entry::Files),
        folders: state(Entry::Folders),
        error: None,
    }
}

fn entry_state(entry: Entry, exe: Option<&Path>) -> State {
    let key = format!(r"{CLASSES}\{}\command", entry.keys()[0]);
    if let Some(command) = reg::read(reg::Root::User, &key) {
        let current = exe.is_some_and(|exe| same_command(&command, &command_for(exe, entry)));
        return State::User { current };
    }
    if reg::read(reg::Root::Machine, &key).is_some() {
        return State::Machine;
    }
    State::Off
}

/// Adds the entry for this copy of Ettin Edit, or takes it away.
pub fn set(entry: Entry, on: bool) {
    let result = match crate::self_update::exe_path() {
        _ if !on => remove(entry, CLASSES),
        Some(exe) => write(entry, CLASSES, &exe),
        None => Err(t!("explorer-no-exe")),
    };
    reg::notify_shell();
    refresh();
    if let Err(e) = result {
        let mut cached = STATUS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(status) = cached.as_mut() {
            status.error = Some(e);
        }
    }
}

/// The command Explorer runs, as the installer writes it.
fn command_for(exe: &Path, entry: Entry) -> String {
    format!("\"{}\" \"{}\"", plain(exe), entry.argument())
}

/// `exe` as the installer writes it. This copy's path is canonicalized,
/// which on Windows gives a `\\?\` path; without this the installer's own
/// entries would read as another copy's, and the icon and command would carry
/// the prefix.
fn plain(exe: &Path) -> String {
    let path = exe.display().to_string();
    let short = if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = path.strip_prefix(r"\\?\")
        && rest.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && rest.as_bytes().get(1) == Some(&b':')
    {
        rest.to_owned()
    } else {
        return path;
    };
    // Past MAX_PATH only the \\?\ form works.
    if short.len() < 260 { short } else { path }
}

/// Paths in Windows don't care about case.
fn same_command(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

fn write(entry: Entry, base: &str, exe: &Path) -> Result<(), String> {
    let icon = format!("{},0", plain(exe));
    let command = command_for(exe, entry);
    let label = entry.label();
    for key in entry.keys() {
        let key = format!(r"{base}\{key}");
        let fail = |e: String| t!("explorer-menu-failed", error = e);
        reg::write(reg::Root::User, &key, None, &label).map_err(fail)?;
        reg::write(reg::Root::User, &key, Some("Icon"), &icon).map_err(fail)?;
        reg::write(reg::Root::User, &format!(r"{key}\command"), None, &command).map_err(fail)?;
    }
    Ok(())
}

fn remove(entry: Entry, base: &str) -> Result<(), String> {
    for key in entry.keys() {
        reg::delete_tree(reg::Root::User, &format!(r"{base}\{key}"))
            .map_err(|e| t!("explorer-menu-failed", error = e))?;
    }
    Ok(())
}

/// The few registry calls this needs, straight from advapi32.
#[allow(unsafe_code)]
mod reg {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};

    #[derive(Clone, Copy)]
    pub enum Root {
        User,
        Machine,
    }

    type Hkey = isize;

    impl Root {
        fn handle(self) -> Hkey {
            // The predefined keys are 32-bit values, sign-extended.
            match self {
                Root::User => 0x8000_0001_u32 as i32 as isize,
                Root::Machine => 0x8000_0002_u32 as i32 as isize,
            }
        }
    }

    const ERROR_SUCCESS: i32 = 0;
    const ERROR_FILE_NOT_FOUND: i32 = 2;
    const ERROR_MORE_DATA: i32 = 234;
    const KEY_SET_VALUE: u32 = 0x0002;
    const REG_SZ: u32 = 1;
    const RRF_RT_REG_SZ: u32 = 0x0000_0002;
    const SHCNE_ASSOCCHANGED: i32 = 0x0800_0000;
    const SHCNF_IDLIST: u32 = 0;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegCreateKeyExW(
            key: Hkey,
            sub_key: *const u16,
            reserved: u32,
            class: *const u16,
            options: u32,
            sam: u32,
            security: *const c_void,
            result: *mut Hkey,
            disposition: *mut u32,
        ) -> i32;
        fn RegSetValueExW(
            key: Hkey,
            name: *const u16,
            reserved: u32,
            kind: u32,
            data: *const u8,
            size: u32,
        ) -> i32;
        fn RegGetValueW(
            key: Hkey,
            sub_key: *const u16,
            value: *const u16,
            flags: u32,
            kind: *mut u32,
            data: *mut c_void,
            size: *mut u32,
        ) -> i32;
        fn RegDeleteTreeW(key: Hkey, sub_key: *const u16) -> i32;
        fn RegCloseKey(key: Hkey) -> i32;
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHChangeNotify(event: i32, flags: u32, item1: *const c_void, item2: *const c_void);
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn error_text(code: i32) -> String {
        std::io::Error::from_raw_os_error(code).to_string()
    }

    /// A key's string value; `None` when there is no such key or value.
    pub fn read(root: Root, key: &str) -> Option<String> {
        let key = wide(key);
        let mut buf = vec![0u16; 512];
        loop {
            let mut size = (buf.len() * 2) as u32;
            // SAFETY: the strings are NUL-terminated and `buf` holds `size`
            // bytes; RegGetValueW writes at most that and sets `size`.
            let status = unsafe {
                RegGetValueW(
                    root.handle(),
                    key.as_ptr(),
                    null(),
                    RRF_RT_REG_SZ,
                    null_mut(),
                    buf.as_mut_ptr().cast(),
                    &mut size,
                )
            };
            match status {
                ERROR_SUCCESS => {
                    let len = (size as usize / 2).min(buf.len());
                    let text = String::from_utf16_lossy(&buf[..len]);
                    return Some(text.trim_end_matches('\0').to_owned());
                }
                ERROR_MORE_DATA if buf.len() < 1 << 16 => {
                    buf.resize((size as usize).div_ceil(2).max(buf.len() * 2), 0)
                }
                _ => return None,
            }
        }
    }

    /// Sets a string value, making the key if it isn't there. `name` `None`
    /// is the key's default value.
    pub fn write(root: Root, key: &str, name: Option<&str>, value: &str) -> Result<(), String> {
        let key = wide(key);
        let name = name.map(wide);
        let value = wide(value);
        let mut handle: Hkey = 0;
        // SAFETY: NUL-terminated strings; `handle` receives the opened key.
        let status = unsafe {
            RegCreateKeyExW(
                root.handle(),
                key.as_ptr(),
                0,
                null(),
                0,
                KEY_SET_VALUE,
                null(),
                &mut handle,
                null_mut(),
            )
        };
        if status != ERROR_SUCCESS {
            return Err(error_text(status));
        }
        // SAFETY: `handle` is open; the data is `value`, NUL included, in bytes.
        let status = unsafe {
            RegSetValueExW(
                handle,
                name.as_ref().map_or(null(), |n| n.as_ptr()),
                0,
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            )
        };
        // SAFETY: closes the key opened above, once.
        unsafe {
            RegCloseKey(handle);
        }
        if status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(error_text(status))
        }
    }

    /// Deletes a key with everything under it. A key that isn't there is fine.
    pub fn delete_tree(root: Root, key: &str) -> Result<(), String> {
        let key = wide(key);
        // SAFETY: NUL-terminated string.
        let status = unsafe { RegDeleteTreeW(root.handle(), key.as_ptr()) };
        match status {
            ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
            e => Err(error_text(e)),
        }
    }

    /// Tells Explorer that what files open with has changed.
    pub fn notify_shell() {
        // SAFETY: SHCNE_ASSOCCHANGED takes no items.
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, null(), null()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_match_the_installer() {
        let exe = Path::new(r"C:\Program Files\Ettin Edit\ettin-edit.exe");
        assert_eq!(
            command_for(exe, Entry::Files),
            r#""C:\Program Files\Ettin Edit\ettin-edit.exe" "%1""#
        );
        assert_eq!(
            command_for(exe, Entry::Folders),
            r#""C:\Program Files\Ettin Edit\ettin-edit.exe" "%V""#
        );
        assert!(same_command(
            r#""c:\program files\ettin edit\ETTIN-EDIT.exe" "%1" "#,
            &command_for(exe, Entry::Files)
        ));
    }

    #[test]
    fn canonical_paths_match_the_installer() {
        // What canonicalize gives for this copy's own path on Windows.
        let exe = Path::new(r"\\?\C:\Program Files\Ettin Edit\ettin-edit.exe");
        assert_eq!(
            command_for(exe, Entry::Files),
            r#""C:\Program Files\Ettin Edit\ettin-edit.exe" "%1""#
        );
        assert_eq!(
            plain(Path::new(r"\\?\UNC\server\share\ettin-edit.exe")),
            r"\\server\share\ettin-edit.exe"
        );
        // Not a drive or a share: left alone.
        let volume = r"\\?\Volume{0}\ettin-edit.exe";
        assert_eq!(plain(Path::new(volume)), volume);
        // Too long for the plain form.
        let long = format!(r"\\?\C:\{}\ettin-edit.exe", "a".repeat(260));
        assert_eq!(plain(Path::new(&long)), long);
    }

    #[test]
    fn writes_and_removes_entries() {
        // Under a key of its own, not the real Software\Classes.
        let base = format!(
            r"Software\Ettin Edit Tests\shell-menu-{}",
            std::process::id()
        );
        let exe = Path::new(r"C:\Tools\ettin-edit.exe");
        write(Entry::Folders, &base, exe).unwrap();
        for key in Entry::Folders.keys() {
            let key = format!(r"{base}\{key}");
            assert_eq!(
                reg::read(reg::Root::User, &format!(r"{key}\command")).as_deref(),
                Some(r#""C:\Tools\ettin-edit.exe" "%V""#)
            );
            assert!(reg::read(reg::Root::User, &key).is_some());
        }
        remove(Entry::Folders, &base).unwrap();
        for key in Entry::Folders.keys() {
            assert_eq!(reg::read(reg::Root::User, &format!(r"{base}\{key}")), None);
        }
        // Removing again is fine.
        remove(Entry::Folders, &base).unwrap();
        reg::delete_tree(reg::Root::User, r"Software\Ettin Edit Tests").unwrap();
    }
}
