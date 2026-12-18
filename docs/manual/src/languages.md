# Languages in Ettin Edit

Ettin Edit colours code with Sublime Text–style grammars. It ships with the
usual set (C, C++, C#, Java, Python, Rust, Go, JavaScript, HTML, CSS, SQL,
Markdown, JSON, YAML, XML, shell scripts and more), plus its own grammars for:

- TOML
- INI and other key/value files: `.ini`, `.cfg`, `.conf`, `.properties`,
  `.desktop`, `.reg`, `.inf`, `.editorconfig`, `.gitconfig` and systemd units
  (`.service`, `.socket`, `.timer` and the rest)
- TypeScript (`.ts`, `.mts`, `.cts`) and TSX
- PowerShell
- Dockerfile (also `Containerfile` and `Dockerfile.*`)
- HL7 v2 messages (the separators are read from each `MSH` segment)
- Kotlin, Swift, Dart, Zig
- CMake, Nginx, `.env` files
- Protocol Buffers, GraphQL, Terraform / HCL
- CSV (`.csv`) and TSV (`.tsv`)

## Choosing a language

Pick a language for the current file from the **Language** menu, or click the
language on the status bar. Ettin Edit chooses one when a file opens, by its
name, its extension and finally its first line (a shebang such as
`#!/usr/bin/env python3`).

Formatting a whole tab as JSON or XML sets its language too, and so does
showing a Plain Text tab as a [table](tables.md).

New tabs start in Plain Text. To start them in another language, choose it
next to **New tabs start in** in **Settings > Preferences > Files and
Startup**.

### Pasted text

When you paste into an empty new tab, Ettin Edit sets the tab's language if
it's sure what the text is:

| Language | What it looks for |
| --- | --- |
| JSON | An object or a list that is valid JSON |
| XML | Well-formed XML that isn't HTML |
| CSV and TSV | At least three lines with the same number of commas, semicolons or tabs |
| Markdown | Fenced code, several headings, or a heading or a list together with each other or with links |
| HL7 | An HL7 v2 message, batch or file: text that starts with `MSH\|`, `BHS\|` or `FHS\|` |

Anything else keeps the language the tab has. So does a tab whose language
you chose yourself, and one that belongs to a file.

JSON or XML on one long line (500 characters or more) is also formatted, with
the same indent as **Format JSON** and **Format XML**. That is an undo step of
its own: <kbd>Ctrl+Z</kbd> gives back the line as you pasted it. Text over 2
million characters isn't formatted.

The [viewer for the language](view.md#viewers-that-open-by-themselves) then
opens; for HL7, that is the [HL7 Viewer](plugins.md#hl7-viewer) sample
plugin's, when it's installed. To turn any of this off, see **Pasting and
viewers** in [Preferences](preferences.md#editing).

### Pinned languages

Pin the languages you use most to keep them at the top of the lists, in the
order you pinned them:

- click the pin next to a language in the status bar's list, or
- choose **Language > Pin** followed by the name of the current tab's
  language.

Do the same again to unpin it. Pinned languages come first in the
**Language** menu, the status bar's list and the languages in
[Customise Toolbar](toolbar.md#customising). Plain Text can be pinned too.

### Recent languages

Below the pinned languages, the same three lists show the last five languages
you used under **Recent**, newest first: those you picked yourself, and those
set by formatting, by showing a table or from pasted text. A pinned language
isn't repeated there.

## Adding languages

You can add your own languages, or replace a built-in one, in three ways:

- fill in the **Define Language** form (the quickest),
- write a short `.lang.json` file (no regular expressions needed), or
- drop in a `.sublime-syntax` grammar.

## The languages folder

Put language files in the `languages` folder inside the Ettin Edit settings
folder:

- Linux: `~/.config/EttinEdit/languages`
- Windows: `%APPDATA%\EttinEdit\languages`

Language > Open Languages Folder opens it (and creates it the first time).
Language > Define Language… fills in a form and saves the file there, and
Language > New Language… puts a commented template there and opens it.
Ettin Edit reads the folder when it starts, and while it runs it notices
when you add or save a file there and reloads it within a second, so tabs in
that language are coloured again straight away. Language > Reload Languages
reads the whole folder again.

- When a file you save has a mistake, Ettin Edit keeps the version that
  worked before and shows a message with the file, the line and an **Open**
  button.

- A file that cannot be loaded at start-up is skipped. Ettin Edit tells you which file it
  was and why; the other files still load.
- A language with the same name as a built-in one replaces it. For example, a
  file with `"name": "Python"` takes over `.py` files.
- If two of your files use the same name, the one that comes later in
  alphabetical order wins.

## Define Language

**Language > Define Language…** describes a simple language in a form, with a
live preview, and saves it as a `.lang.json` file in the languages folder.

<p><img class="screenshot" src="images/define-language.png" alt="The Define Language window filled in for Gcode: extensions gcode nc, line comment semicolon, block comment in round brackets, a Motion keyword list G0 G1 G2 G3 coloured as Keywords and a Machine list M3 M5 M30 coloured as Functions; on the right a preview of a G-code file with the codes, comments and numbers coloured"></p>

- **Name** is what the **Language** menu shows, and **File extensions** (separated by
  spaces, such as `gcode nc`) decide which files open in it.
- **Line comment** markers (separated by spaces) and a **Block** comment's
  start and end.
- **Strings** in `"…"`, `'…'` or both, whether **\\** escapes the next
  character, and whether they **Can span lines**.
- **Colour numbers**, and **Also right after a letter (X10)** for languages
  such as G-code where a letter and a number go together; without it, the
  `10` in `X10` stays uncoloured like part of a name. **Ignore case in keywords** so that `IF`, `If` and `if` all match.
- **Operators** (separated by spaces) and **Folding** pairs, such as
  `{ }, if end`, for [code folding](#code-folding).
- **Keyword lists**: give each list a name, its words (separated by spaces)
  and one of the [Simple theme colours](themes.md#simple-and-advanced):
  Keywords, Functions, Types, Numbers, Strings, Comments, Tags, Attributes or
  Errors. **+ Add list** adds another.

The preview on the right shows a sample made from what you've typed. **Use
current tab** previews the active tab's first lines instead, and you can type
or paste your own text into the preview too. **Save Language** writes
`languages/<name>.lang.json`, reloads the languages and switches open tabs
with its extensions to it.

To change a language later, pick it from the **Language** list at the top of
the window (or open the window while its `.lang.json` file is the active tab).
The form shows any file that only uses what the form has. A file that uses
more, such as a `first_line` pattern or a `type` keyword group, opens with a
note saying what the form can't show and an **Open the JSON** button.
**Edit JSON instead** opens the file (or, for a new language, the commented
template) in a tab.

The form keeps to what most simple languages need. Rules made of regular
expressions or nested parts are for [Sublime Text grammars](#sublime-text-grammars-sublime-syntax).

## User-defined languages (`.lang.json`)

A `.lang.json` file describes a language by its comments, strings and
keywords. Ettin Edit turns it into a grammar when it loads it. Save the file
as `<anything>.lang.json`, for example `mylang.lang.json`.

Here is a complete example. Keys that start with `_` are notes and are
ignored, so you can keep them as comments:

```json
{
  "_about": "An Ettin Edit user-defined language. Keep it in the languages folder as <something>.lang.json, then choose Language > Reload Languages. Keys that start with _ are notes and are ignored.",

  "name": "My Language",
  "extensions": ["mylang"],

  "_first_line": "Optional regular expression tried on the first line of files whose extension is unknown, for example a shebang.",
  "first_line": "^#!.*\\bmylang\\b",

  "_case_sensitive": "false makes keywords match in any case (IF, If, if).",
  "case_sensitive": true,

  "line_comment": ["//", "#"],
  "block_comment": [["/*", "*/"]],

  "_strings": "Each entry is [open, close] or [open, close, escape]. Strings end at the end of the line unless multiline_strings is true.",
  "strings": [["\"", "\"", "\\"], ["'", "'", "\\"]],
  "multiline_strings": false,

  "_keywords": "Groups: keyword, type, constant, builtin, modifier, operator, variable, or a scope name such as support.class.",
  "keywords": {
    "keyword": ["if", "then", "else", "elif", "end", "while", "for", "in", "return", "break"],
    "type": ["int", "float", "string", "bool"],
    "constant": ["true", "false", "nil"],
    "builtin": ["print", "len", "open"]
  },

  "operators": ["+", "-", "*", "/", "%", "=", "==", "!=", "<", "<=", ">", ">=", "&&", "||", "!"],
  "numbers": true,

  "_folding": "Pairs that open and close a block, for code folding: brackets such as { } or words such as if … end.",
  "folding": [["{", "}"], ["if", "end"]]
}
```

Only `name` is required. Everything else is optional.

| Key | Meaning | Default |
| --- | --- | --- |
| `name` | The name shown in the **Language** menu. | (required) |
| `extensions` | File extensions without the dot, such as `["mylang", "ml2"]`. A single string also works. | none |
| `first_line` | A regular expression tried on the first line of a file whose extension is not known, such as a shebang. | none |
| `case_sensitive` | `false` makes keywords match in any case (`IF`, `If`, `if`). | `true` |
| `line_comment` | Markers that start a comment running to the end of the line. A single string also works. | none |
| `block_comment` | `[open, close]` pairs, such as `[["/*", "*/"]]`. | none |
| `strings` | `[open, close]` or `[open, close, escape]` entries. When the escape is the same as the close (`["'", "'", "'"]`), a doubled quote stays inside the string, as in SQL. | none |
| `multiline_strings` | `true` lets strings run over several lines. Otherwise a string ends at the end of its line, so a missing quote only spoils one line. | `false` |
| `keywords` | Groups of words, coloured by group (see below). Words match whole words only. | none |
| `keyword_lists` | Named word lists coloured with a [Simple theme colour](themes.md#simple-and-advanced), as Define Language writes them: `[{"name": "Motion", "colour": "keywords", "words": ["G0", "G1"]}]`. The colour is one of `keywords`, `functions`, `types`, `numbers`, `strings`, `comments`, `tags`, `attributes` or `errors`. | none |
| `operators` | Symbols to colour as operators, such as `"+"` or `"=="`. | none |
| `numbers` | Colour numbers (`42`, `3.14`, `1e-9`, `0xFF`). | `true` |
| `numbers_after_letters` | Also colour a number right after one letter, such as the `10` in G-code's `X10`. Longer words (`abc12`) are left alone. | `false` |
| `folding` | Pairs that open and close a block, such as `[["{", "}"], ["begin", "end"]]`. Code folding follows them; word pairs are coloured as keywords. Without pairs, `( )`, `[ ]` and `{ }` fold, or failing that, indentation. | none |

A key Ettin Edit does not recognise is reported as an error, so a typo such as
`"line_coment"` does not go unnoticed.

### Keyword groups

The group name decides the colour, using the same scopes as the built-in
grammars, so every theme already knows how to colour them:

| Group | Used for | Scope |
| --- | --- | --- |
| `keyword` | control words: `if`, `while`, `return` | `keyword.control` |
| `type` | type names: `int`, `string` | `storage.type` |
| `constant` | `true`, `false`, `null` | `constant.language` |
| `builtin` (or `function`) | built-in functions | `support.function` |
| `modifier` | `public`, `static`, `const` | `storage.modifier` |
| `operator` | word operators: `and`, `or`, `not` | `keyword.operator.word` |
| `variable` | `self`, `this` | `variable.language` |

Plural names (`keywords`, `types` and so on) work too. For anything else, use a
scope name with a dot, such as `"support.class"` or `"entity.name.tag"`.

## Sublime Text grammars (`.sublime-syntax`)

For full control, write a grammar in the
[sublime-syntax format](https://www.sublimetext.com/docs/syntax.html) and save
it in the languages folder with the `.sublime-syntax` extension. Ettin Edit
loads it as it is.

- The grammar's `name` is what the **Language** menu shows. Without one, the
  file name is used.
- `file_extensions` and `first_line_match` decide which files it opens.
- The grammar needs a `main` context, and every context it refers to must
  exist. A grammar that fails these checks is skipped with a message, rather
  than leaving files uncoloured.
- Ettin Edit uses the [syntect](https://github.com/trishume/syntect) engine,
  which supports nearly all of the format. Grammars that need the newest
  Sublime Text features (such as `extends` or `branch_point`) may not load.

Only use grammars whose licence lets you use them.

## Indentation

Each language can have its own tab width and tabs-or-spaces, set under
[Preferences > Languages](preferences.md#languages). Out of the box JSON and
YAML use 2 spaces, and Makefiles and Go use tabs. When **Detect indentation
when a file opens** is on (the default), a file that's already indented a
clear way keeps its own style.

## Colours

Grammars only label the text (a keyword, a string, a comment). The theme
decides the colours, so a new language follows whichever theme you pick from
**View > Theme**.

## Code folding

Folding follows each language's grammar, so a block ends where its closing
bracket, tag or keyword is, wherever the indentation says it does. What folds:

- brackets: `{ }`, `[ ]` and `( )` spread over several lines; brackets inside
  strings and comments don't count
- tags in HTML, XML, SVG and JSX (`<br>` and other empty HTML elements, and
  `<tag/>`, don't open a block), and the code inside `<script>` and `<style>`
- keyword blocks: Ruby and Lua (`def`/`function`/`if`/`do` … `end`), shell
  scripts (`if` … `fi`, `case` … `esac`, `do` … `done`), Pascal (`begin` …
  `end`), CMake (`if()` … `endif()` and the rest), and `folding` pairs in
  `.lang.json` languages
- LaTeX `\begin{…}` … `\end{…}`
- `[sections]` in INI and TOML files, and Markdown headings (down to the next
  heading of the same or a higher level) and fenced code blocks
- comment blocks: a multi-line comment, or two or more lines of line comments
- `#region` … `#endregion` markers, in a comment (`// #region Name`,
  `<!-- #region -->`) or as C#'s and C++'s `#region` / `#pragma region`

The line with the closing bracket stays visible, so `} else {` keeps working.
Python, YAML, Haskell, Makefiles, plain text and files without any blocks fold
by indentation, as do files over 300,000 lines.

## Completion and parameter hints

As you type, the completion list offers words from the document, the
language's keywords, and the functions it knows about. A function shows its
signature next to its name. Ctrl+Space opens the list early.

Typing `(` after a function's name shows its parameters above the caret, with
the one you're typing in bold. It follows the caret from argument to argument
and closes when you leave the call or press Esc. Ctrl+Shift+Space shows it
again. The signatures come from:

- the functions the document itself defines (Rust, C, C#, Java, Kotlin, Go,
  JavaScript, TypeScript, PHP, Python, Ruby, Lua and the other languages the
  function list understands), and
- lists of common built-in and library functions for Python, JavaScript and
  TypeScript, Rust, C, C++, C#, Java, Go, PHP, Lua, Ruby, Kotlin, Swift, SQL,
  PowerShell and CSS. HTML, CSS, SQL and shell scripts have keyword lists.

Languages without a list (including your own `.lang.json` ones) still complete
the keywords their grammar colours.

Each of these can be turned off in the **Settings** menu or in **Preferences**:
Word Completion, Keyword and Function Completion, and Parameter Hints.

### Your own lists

Put `.json` files in the `api` folder next to the `languages` folder
(**Language > Open Completion Lists Folder** creates it with an example), then
choose **Language > Reload Languages**. A list adds to the built-in one for the
same language:

```json
{
  "languages": ["Python"],
  "ignore_case": false,
  "keywords": ["my_keyword"],
  "functions": [
    "my_function(first, second=2) -> int",
    {"signature": "mymodule.helper(path, *, verbose=False)", "doc": "Shown under the signature."}
  ]
}
```

| Key | What it is |
| --- | --- |
| `languages` | The languages the list is for, named as in the **Language** menu. |
| `ignore_case` | `true` when `IF` and `if` are the same word (SQL, PowerShell). |
| `keywords` | Words to offer in the completion list. |
| `functions` | Signatures, `name(parameters)` with anything after the `)`, such as a return type. A qualified name (`os.path.join`, `std::mem::swap`, `Math.max`) matches calls written either way, `join(` or `os.path.join(`. Write `{"signature": …, "doc": …}` to add a description. |
