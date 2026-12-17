# Troubleshooting and FAQ

## Ettin Edit won't start on Linux

Run `ettin-edit` in a terminal to see the error. The usual cause is a missing
desktop library when using the `.tar.gz`: install OpenGL and, on X11,
`libxkbcommon-x11` (`sudo apt install libxkbcommon-x11-0 libgl1` on Debian
and Ubuntu). The `.deb`, `.rpm`, Arch and Flatpak packages install these for
you, and the AppImage brings its own `libxkbcommon`; the `.tar.gz` uses the
ones on your system.

## The software centre says "No software repository included" or "Unknown licence"

You opened the downloaded `.deb` file in GNOME Software (the Software app on
Zorin OS and many Ubuntu-based systems). That page only reads the package's
basic fields, so it says this for every `.deb`, even though Ettin Edit's has
the licence, release notes and update repository. Install it anyway: the
details show once it's installed, and updates arrive through your software
updater. For the full page before installing, use the Flatpak, or add the
Ettin Edit repository first. See [Why a downloaded .deb shows "Unknown
licence"](installing.md#why-a-downloaded-deb-shows-unknown-licence).

A `.deb` from before 1.4.0 really had no package information: install the
latest one once.

## The title bar looks different from other apps

On Linux the title bar (the strip with the window title and the minimise,
maximise and close buttons) is drawn by your desktop where it can be:

- **KDE Plasma, Xfce, Cinnamon, MATE, Sway, Hyprland, any X11 session, and
  Windows:** the desktop draws it, so it matches your other apps and your
  window decoration theme.
- **GNOME on Wayland** (and some other Wayland desktops, such as Weston):
  GNOME leaves the title bar to each app. Since 2.8.2 Ettin Edit draws a
  GNOME-style one, light or dark to follow **Settings > Appearance** in
  GNOME, with the buttons in the order GNOME is set to.

Versions before 2.8.2 showed a plain grey strip with square buttons there.
Update to get the GNOME-style title bar.

If you'd rather have your desktop draw it on GNOME, start Ettin Edit as an
X11 app with `WAYLAND_DISPLAY= ettin-edit`; GNOME then draws the title bar,
though text can look slightly blurry on a scaled display.

## A file opened in the running window instead of a new one

That's the **Single Window** setting. Turn it off in the **Settings** menu, or
start Ettin Edit with `--multi-instance`, to get separate windows. See
[One window or several](files.md#one-window-or-several).

## The text looks garbled: `Ã©` instead of `é`

Ettin Edit guessed the wrong encoding. Choose **Encoding > Reopen With** and
pick the right one; for files from older Windows programs it's usually
**Windows-1252**. See [Encodings](encodings.md).

## Saving says a character can't be saved

The file's encoding can't hold that character (for example `€` in
ISO-8859-1). Choose **Encoding > UTF-8** and save again, or remove the
character. Nothing is lost while you decide.

## Text in another script shows as boxes

Ettin Edit draws scripts its own fonts don't cover (Chinese, Japanese,
Korean, Bangla, Hindi, Tamil, Thai and others) with a font from your
system. Boxes mean no installed font covers that script. Install one and
restart Ettin Edit:

- **Arch, CachyOS:** `noto-fonts` (most scripts) and `noto-fonts-cjk`.
- **Debian, Ubuntu:** `fonts-noto-core` and `fonts-noto-cjk`.
- **Fedora:** `google-noto-sans-bengali-fonts` and the like, one per script,
  or `google-noto-sans-cjk-fonts`.
- **Windows:** the fonts come with Windows. If a script is missing, add its
  language under **Settings > Time & language > Language & region**, which
  also installs its font.

Arabic and Hebrew show their letters but left to right, because Ettin Edit
doesn't lay out right-to-left text yet.

## A shortcut doesn't work

- Open the [command palette](view.md#command-palette) (<kbd>F1</kbd>) and
  find the command: it shows the shortcut actually in use.
- Check the [Shortcut Mapper](shortcuts.md#changing-shortcuts) for a clash
  with another command or a plugin.
- Your desktop may be using the keys itself. GNOME, KDE and Windows all
  reserve a few <kbd>Ctrl+Alt</kbd> combinations. Pick another shortcut for
  the command.

## A plugin doesn't run

1. Open **Plugins > Manage Plugins…** and look under the plugin's name for
   the reason.
2. Check **Plugins > Plugin Log** for errors.
3. Make sure Python 3 or Node.js is installed, or set its path in
   [Preferences > Plugins](preferences.md#plugins).
4. If you chose **Don't Allow** earlier, turn the plugin back on in Manage
   Plugins.

## The update check says it couldn't reach GitHub

Ettin Edit needs to reach `api.github.com` to check for updates, and
`github.com` to download them. Behind a
proxy or firewall that blocks it, check the
[releases page](https://github.com/Tharkis/Ettin-Edit/releases) in your
browser instead, and turn off **Help > Check for Updates Automatically**.

## Update Now says the install failed

- **"needs an administrator password, and none was given"**: the password
  prompt was closed. Click **Try Again**.
- **pacman says it couldn't lock the database**: another package manager is
  running (a system update, perhaps). Let it finish, then **Try Again**.
- **"didn't match its checksum"**: the download was damaged or changed on the
  way. Try again later, or download the file from the release page.
- **Can't write to the folder**: a `.tar.gz` or `.zip` copy unpacked
  somewhere only an administrator can change (such as `/opt`) can't replace
  itself. Download the new version from the release page, or move Ettin Edit
  to a folder of your own.

## The scroll bar settles after resizing a huge file

With word wrap on, resizing the window wraps the lines you can see straight
away and the rest of the file in the background, so the window never freezes.
In a file with hundreds of thousands of long lines that takes a second or
two, and until it finishes the scroll bar's size and the document map can
shift a little. The text at the top of the view stays where it is.

## I edited settings.json by hand

You can do that while Ettin Edit runs: when you save the file, Ettin Edit
reads it again within a second and uses the new settings. If the file has a
mistake (a missing comma, say), the settings you had stay in use and a message
names the line and column, with an **Open** button that takes you there. Fix
it and save again. The same goes for themes, languages, translations and
recipes.

Ettin Edit doesn't write its own copy over a `settings.json` you've just
changed: it reads your version first.

## I imported settings and want my old ones back

**Import Settings…** copies each file it replaces to a folder named after the
date and time under `backups` in the
[settings folder](folders.md#the-settings-folder) (**Settings > Open Settings
Folder**). Close Ettin Edit, copy the files from there back to the settings
folder, and start it again.

## I closed a file without saving

If **Remember Unsaved Changes on Exit** is on (the default), quitting never
throws changes away. Closing a single tab does ask first, though, and
**Don't Save** really doesn't save. If the file was saved at some point,
your file manager's trash or your backups may still have an older copy.

## Where do I report a bug or ask for a feature?

On the [issues page](https://github.com/Tharkis/Ettin-Edit/issues). Say which
version you have (**Help > About Ettin Edit**) and which system you use, and
attach the plugin log if a plugin is involved.

## Is Ettin Edit Notepad++?

No. It's inspired by Notepad++ and shares none of its code; every line was
written for Ettin Edit. It's free and open source under the MIT licence.

## Who gets the spoon?

Still being decided. Please don't open an issue about it.
