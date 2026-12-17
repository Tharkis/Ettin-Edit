# A tour of the window

Ettin Edit draws its whole window itself, so it looks the same on Linux and
Windows and follows the colours of the theme you pick.

<p><img class="screenshot" src="images/dark.png" alt="Ettin Edit with a JSON file open and the JSON tree panel beside it"></p>

## The Welcome tab

The first time Ettin Edit starts, it opens a **Welcome** tab: what the
editor is for, the four things to try first (Transform, the command palette,
recipes and Filter Through Command), and what's new in this version. Click a
card to open it.

<p><img class="screenshot" src="images/welcome.png" alt="The Welcome tab: Welcome to Ettin Edit, cards for Transform, Command palette (F1), Recipes (Ctrl+Alt+R) and Filter Through Command (Ctrl+Alt+P), buttons Try it on sample text, Open the manual and Open a file, and What's new in 2.2.0 on the right"></p>

- **Try it on sample text** opens a new tab with a few log lines and a line
  of JSON, and a two-step guided tour above it: keep only the ERROR lines
  with Keep Matching Lines, then turn the JSON into YAML with Convert to.
  **Show me** does each step for you; **End tour** puts the tour away.
- After an update, the tab opens once more, headed **What's new**, with the
  new version's release notes.
- **Show this tab when Ettin Edit starts** opens it every time.
  **Help > Welcome** (or **?** on the toolbar) opens it whenever you like.

The Welcome tab can't be edited or saved, and isn't kept between sessions.

From top to bottom:

## The menu bar

You can hide the menu bar to give the window a cleaner look: choose
**View > Menu Bar** or press <kbd>Ctrl+M</kbd>. While it's hidden, tap
<kbd>Alt</kbd> on its own to show it for a moment; it goes away again when you
run a command, press <kbd>Escape</kbd> or <kbd>Alt</kbd>, or click elsewhere.
Press <kbd>Ctrl+M</kbd> (or use **View > Menu Bar** from the shown menu, or
right-click the toolbar) to keep it showing again. The
[toolbar](toolbar.md#collapsing-and-hiding) can be hidden too, and Ettin Edit
remembers both choices.

| Menu | What's in it |
| --- | --- |
| **File** | New, open, save, recent files, print, rename, workspace folders, close |
| **Edit** | Undo, clipboard, line operations, comments, multi-select, completion, column editor, read-only |
| **Search** | Find, replace, Find in Files, marks, Go to Line, bookmarks |
| **View** | Word wrap, symbols, panels, split view, folding, zoom, distraction-free mode, the menu bar, the toolbar and the **Theme** |
| **Encoding** | The encoding the file is saved in, or read it again in another one |
| **Language** | Pick the highlighting language, add your own languages |
| **Transform** | Everything that changes the text: filter through a shell command, [recipes](recipes.md), [macros](macros.md), find and replace, lines, case, Convert to, encoding and hashes, JSON and XML formatting |
| **Tools** | Tools that look at the text without changing it: Compare, CsvQuery, JSON Tree, the XPath panel, XML checks and XSL Transform |
| **Plugins** | Your plugins' commands, and managing plugins |
| **Settings** | Preferences, the Shortcut Mapper, Customise Toolbar and quick on/off switches |
| **Help** | The Welcome tab, this manual, update checks and About |

Until 2.1 there were also **Theme** and **Macro** menus; they are
**View > Theme** and **Transform > Macros** now.

Under the menu bar is the [toolbar](toolbar.md): tabs of buttons for the
commands you use most. Right-click it to customise it, or press
<kbd>Ctrl+F1</kbd> to collapse it to its tab names. Its Home tab puts
transforms first, **?** at its right opens the Help menu, and **☰ Simplified**
makes it one row of small buttons.

**Help > About Ettin Edit** shows the version you have.

Right-clicking the text gives you Cut, Copy and Paste, the commands that fit
what you clicked (a selection, or a JSON, XML or CSV file), then the whole
**Transform** menu, **Recipes** and **More Edit Commands**, so you rarely need
to go up to the menu bar. See [the right-click menu](transform.md#the-right-click-menu).

## Tabs

Each open file has a tab. A dot on a tab means it has unsaved changes, and a
pin means it's [pinned](files.md#tabs). At the end of the tab bar:

- **+** opens a new, empty tab (<kbd>Ctrl+N</kbd>).
- **⏷** opens the [tab list](view.md#tab-list), handy when there are more
  tabs than fit.

Right-click a tab for close, pin, split-view and file commands. Hover over it
to see the file's full path.

When the window is [split in two](view.md#split-view), each half has its own
tab bar.

## The find bar

<kbd>Ctrl+F</kbd> or <kbd>Ctrl+H</kbd> opens the find bar above the text.
See [Finding and replacing](search.md).

## The editor

The text itself, with the **gutter** on its left:

- line numbers,
- bookmarks (click the gutter next to a line, or press <kbd>Ctrl+F2</kbd>),
- fold markers: **−** folds a block away and **+** shows it again.

The editor highlights the current line, the bracket matching the one at the
caret, and other places where the selected word appears. Everything it shows
can be turned on and off in the **View** menu.

## Panels

Panels open beside the text and stay until you close them. The JSON tree and
the Markdown Preview also
[open by themselves](view.md#viewers-that-open-by-themselves) for their files.

| Panel | Where | Opens with |
| --- | --- | --- |
| Folder as Workspace | left | **File > Open Folder as Workspace…** |
| Function List | right | **View > Function List** |
| Document Map | right | **View > Document Map** |
| JSON tree | right | <kbd>Ctrl+Alt+J</kbd> |
| Search results | bottom | **Find All** or **Find in Files** |
| XPath | bottom | <kbd>Ctrl+Alt+Shift+E</kbd> |
| CsvQuery | bottom | <kbd>Ctrl+Alt+Q</kbd> |
| Plugin panels | right or bottom | the plugin's own command |

Drag the edge of a panel to resize it.

## The status bar

On the left:

- **The language**, such as *Rust* or *Plain Text*. Click it to choose another,
  or to [pin](languages.md#pinned-languages) the ones you use most.
- **length** (characters) and **lines** in the document.
- In XML files, **the XPath** of the element at the caret. Click it to copy it.
- **● Recording macro** while a [macro](macros.md) is being recorded.
- **Read-only** when the tab is read-only. Click it to allow editing again.

On the right:

- **Ln and Col**, the caret's line and column, followed by **Sel** (how many
  characters are selected) and how many carets there are, when that applies.
  Click it to [go to a line](search.md#go-to-line).
- **The line ending**: *Windows (CR LF)*, *Unix (LF)* or *Macintosh (CR)*.
  Click it to change the document's line endings.
- **The encoding**, such as *UTF-8*. Click it for the
  [Encoding menu](encodings.md).
- **The zoom level**.

## The command palette

Press <kbd>F1</kbd> anywhere. Type a few letters of any command, for example
`dup` for **Edit › Line Operations › Duplicate**, then press <kbd>Enter</kbd>.
Words can be in any order and needn't be complete, and each command shows its
shortcut, so the palette is also a good way to learn them. Commands you used
recently come first, and so does `json` → **Format JSON**: names that start
with what you typed rank above names that only contain it. Your recipes and
your plugins' commands are in the list too.
