//! Recipes: named lists of Transform steps that run one after another on the
//! same text. Each recipe is a JSON file in the recipes folder, so recipes can
//! be replayed, edited by hand and shared.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use serde::{Deserialize, Serialize};
use sha2::Digest;

use crate::editor::lines::{self, CaseKind, SortKind, TrimKind};
use crate::search::{Query, SearchOptions};
use crate::table::export::Output;
use crate::tools::convert::{self, DataFormat};
use crate::tools::json::{self, JsonOp};
use crate::tools::mime::MimeOp;
use crate::tools::pipe::{self, RunError};
use crate::tools::transform::{self, HashKind, LineMatcher, NumberPad};
use crate::tools::xml::{self, XmlOp};
use crate::tools::{ToolError, ToolResult, js, keep_final_newline};

/// The file format version this build writes.
pub const FILE_VERSION: u32 = 1;

fn version() -> u32 {
    FILE_VERSION
}

fn yes() -> bool {
    true
}

fn is_true(b: &bool) -> bool {
    *b
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Recipe {
    #[serde(default = "version")]
    pub version: u32,
    pub name: String,
    /// Stays the same when the recipe is renamed, so shortcuts and toolbar
    /// buttons (which refer to it by this) keep working. Made from the name
    /// when the recipe is first saved; files without one get one on load.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default)]
    pub steps: Vec<RecipeStep>,
    /// Text to try the recipe on in the Recipes window's preview. Saved with
    /// the recipe so it travels with an export.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sample: String,
    /// The file it was read from or saved to.
    #[serde(skip)]
    pub path: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecipeStep {
    #[serde(flatten)]
    pub op: Step,
    /// A switched-off step is kept but skipped.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub enabled: bool,
}

impl From<Step> for RecipeStep {
    fn from(op: Step) -> Self {
        Self { op, enabled: true }
    }
}

/// One step of a recipe. Each turns the whole text it is given into new text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Step {
    /// Replace every match, with the same options as the find bar.
    Replace {
        find: String,
        #[serde(default)]
        replace: String,
        #[serde(default)]
        regex: bool,
        #[serde(default)]
        match_case: bool,
        #[serde(default)]
        whole_word: bool,
        #[serde(default)]
        extended: bool,
    },
    /// Keep (or with `keep` false, remove) the lines that contain `pattern`.
    FilterLines {
        pattern: String,
        #[serde(default)]
        regex: bool,
        #[serde(default)]
        match_case: bool,
        #[serde(default = "yes")]
        keep: bool,
    },
    /// Each distinct line once, the most frequent first, with its count.
    CountDistinct,
    AffixLines {
        #[serde(default)]
        prefix: String,
        #[serde(default)]
        suffix: String,
        #[serde(default)]
        skip_empty: bool,
    },
    NumberLines {
        #[serde(default = "one")]
        start: i64,
        #[serde(default = "one")]
        step: i64,
        #[serde(default = "dot")]
        separator: String,
        #[serde(default)]
        pad: NumberPad,
        #[serde(default)]
        skip_empty: bool,
    },
    Reflow {
        #[serde(default = "eighty")]
        width: usize,
    },
    /// Recipes from 2.0.0 name both formats; still read and run.
    Convert {
        from: DataFormat,
        to: DataFormat,
    },
    /// Converts to `to`, reading the text as `from`, or as the format it
    /// looks like when `from` is left out.
    ConvertTo {
        to: DataFormat,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<DataFormat>,
    },
    /// The text's hash in place of the text.
    Hash {
        kind: HashKind,
    },
    HexEncode,
    HexDecode,
    JwtDecode,
    SortLines {
        #[serde(default = "lexical")]
        kind: SortKind,
        #[serde(default)]
        descending: bool,
    },
    ReverseLines,
    RemoveDuplicates {
        #[serde(default)]
        consecutive: bool,
    },
    RemoveEmptyLines {
        #[serde(default = "yes")]
        blank: bool,
    },
    Trim {
        kind: TrimKind,
    },
    /// All lines on one, joined by spaces.
    JoinLines,
    TabsToSpaces,
    SpacesToTabs {
        #[serde(default)]
        all: bool,
    },
    Case {
        kind: CaseKind,
    },
    /// A MIME Tools encoding or decoding.
    Mime {
        kind: MimeOp,
    },
    Json {
        kind: JsonOp,
    },
    Xml {
        kind: XmlOp,
    },
    /// Sends the text through a shell command. Recipes with one ask before
    /// they run.
    Command {
        command: String,
    },
    /// A transform a plugin adds, with its options.
    Plugin {
        plugin: String,
        transform: String,
        #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
        options: serde_json::Map<String, serde_json::Value>,
    },
    /// A table job (Ettin Edit 2.7): reads the text as a table, runs the
    /// table's steps and writes it out again.
    Table(crate::table::TableJob),
    /// A Columns and Fields command (Ettin Edit 2.6). Its JSON has its own
    /// `op` (`extract_matches`, `align_columns`…), so it must stay last.
    #[serde(untagged)]
    Field(crate::tools::fields::FieldOp),
}

fn one() -> i64 {
    1
}
fn dot() -> String {
    ". ".into()
}
fn eighty() -> usize {
    80
}
fn lexical() -> SortKind {
    SortKind::Lexical
}

/// What the steps may need from where they run.
#[derive(Default)]
pub struct Env<'a> {
    /// One level of indentation, for formatters.
    pub indent: &'a str,
    /// Where commands run.
    pub dir: Option<&'a Path>,
    /// The file being changed, for `ETTIN_FILE`.
    pub file: Option<&'a Path>,
    /// Set to stop a running command.
    pub cancel: Option<&'a AtomicBool>,
    /// Runs plugin steps; without it they fail.
    pub plugins: Option<&'a dyn crate::plugins::headless::PluginTransforms>,
}

/// A step that failed: its index and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    pub step: usize,
    pub message: String,
}

/// Calls `f` with the lines of `text` (without line breaks). A final line
/// break stays a final line break.
fn with_lines(text: &str, f: impl FnOnce(Vec<String>) -> Vec<String>) -> String {
    let (body, trailing) = match text.strip_suffix('\n') {
        Some(body) => (body, true),
        None => (text, false),
    };
    let out = f(body.split('\n').map(str::to_owned).collect()).join("\n");
    if trailing && !out.is_empty() {
        out + "\n"
    } else {
        out
    }
}

fn replace_all(text: &str, query: &Query, template: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for m in query.find_iter(text) {
        out.push_str(&text[last..m.start]);
        out.push_str(&query.expand(text, &m, template));
        last = m.end;
    }
    out.push_str(&text[last..]);
    out
}

/// JSON formatted or minified; text that isn't JSON as JavaScript.
fn json_format(text: &str, indent: Option<&str>) -> ToolResult {
    let out = match json::parse(text) {
        Ok(doc) => doc.write(text, indent, false),
        Err(_) => match indent {
            Some(unit) => js::format(text, unit)?,
            None => js::minify(text)?,
        },
    };
    Ok(keep_final_newline(text, out))
}

impl Step {
    /// True for the steps that run a shell command.
    pub fn is_command(&self) -> bool {
        matches!(self, Step::Command { .. })
    }

    /// True for the steps a plugin does.
    pub fn is_plugin(&self) -> bool {
        matches!(self, Step::Plugin { .. })
    }

    /// Checks the settings without running anything: the patterns compile
    /// and the command is one a recipe can hold.
    pub fn check(&self) -> Result<(), String> {
        match self {
            Step::Replace {
                find,
                regex,
                match_case,
                whole_word,
                extended,
                ..
            } => {
                if find.is_empty() {
                    return Err(t!("recipe-no-find"));
                }
                let opts = SearchOptions {
                    match_case: *match_case,
                    whole_word: *whole_word,
                    regex: *regex,
                    extended: *extended,
                    wrap: false,
                };
                Query::new(find, &opts).map(|_| ())
            }
            Step::FilterLines {
                pattern,
                regex,
                match_case,
                ..
            } => {
                if pattern.is_empty() {
                    return Err(t!("filter-no-pattern"));
                }
                LineMatcher::new(pattern, *regex, *match_case)
                    .map(|_| ())
                    .map_err(|e| e.message)
            }
            Step::Command { command } if command.trim().is_empty() => Err(t!("pipe-no-command")),
            Step::Plugin {
                plugin, transform, ..
            } if plugin.trim().is_empty() || transform.trim().is_empty() => {
                Err(t!("recipe-plugin-step-empty"))
            }
            Step::Convert { to, from } if !DataFormat::SOURCES.contains(from) || from == to => {
                Err(t!("recipe-step-not-allowed"))
            }
            Step::ConvertTo {
                to,
                from: Some(from),
            } if !DataFormat::SOURCES.contains(from) || from == to => {
                Err(t!("recipe-step-not-allowed"))
            }
            Step::Json {
                kind: JsonOp::Validate,
            }
            | Step::Xml {
                kind:
                    XmlOp::CheckSyntax
                    | XmlOp::ValidateSchema
                    | XmlOp::ChooseSchema
                    | XmlOp::XslTransform,
            } => Err(t!("recipe-step-not-allowed")),
            Step::Field(op) => op.check().map_err(|e| e.message),
            Step::Table(job) => job
                .steps
                .iter()
                .filter(|s| s.enabled)
                .try_for_each(|s| s.op.check()),
            _ => Ok(()),
        }
    }

    /// Runs the step on `text`.
    pub fn apply(&self, text: &str, env: &Env) -> ToolResult {
        self.check().map_err(ToolError::new)?;
        let indent = if env.indent.is_empty() {
            "    "
        } else {
            env.indent
        };
        Ok(match self {
            Step::Replace {
                find,
                replace,
                regex,
                match_case,
                whole_word,
                extended,
            } => {
                let opts = SearchOptions {
                    match_case: *match_case,
                    whole_word: *whole_word,
                    regex: *regex,
                    extended: *extended,
                    wrap: false,
                };
                match Query::new(find, &opts).map_err(ToolError::new)? {
                    Some(q) => replace_all(text, &q, replace),
                    None => text.to_owned(),
                }
            }
            Step::FilterLines {
                pattern,
                regex,
                match_case,
                keep,
            } => {
                let matcher = LineMatcher::new(pattern, *regex, *match_case)?;
                transform::filter_lines(text, &matcher, *keep)
            }
            Step::CountDistinct if text.is_empty() => String::new(),
            Step::CountDistinct => transform::count_lines(text),
            Step::AffixLines {
                prefix,
                suffix,
                skip_empty,
            } => transform::affix_lines(text, prefix, suffix, *skip_empty),
            Step::NumberLines {
                start,
                step,
                separator,
                pad,
                skip_empty,
            } => transform::number_lines(text, *start, *step, separator, *pad, *skip_empty),
            Step::Reflow { width } => transform::reflow(text, (*width).clamp(1, 10_000)),
            Step::Convert { from, to } => convert::convert(text, *from, *to, indent)?,
            Step::ConvertTo { to, from } => convert::convert_to(text, *from, *to, "", indent)?.0,
            Step::Hash { kind } => transform::hash(*kind, text.as_bytes()),
            Step::HexEncode => transform::hex_encode(text),
            Step::HexDecode => transform::hex_decode(text)?,
            Step::JwtDecode => transform::jwt_decode(text, indent)?.json,
            Step::SortLines { kind, descending } => with_lines(text, |mut l| {
                lines::sort_lines(&mut l, *kind, *descending);
                l
            }),
            Step::ReverseLines => with_lines(text, |mut l| {
                l.reverse();
                l
            }),
            Step::RemoveDuplicates { consecutive } => {
                with_lines(text, |l| lines::remove_duplicates(l, *consecutive))
            }
            Step::RemoveEmptyLines { blank } => {
                with_lines(text, |l| lines::remove_empty(l, *blank))
            }
            Step::Trim { kind } => with_lines(text, |l| {
                l.iter().map(|l| lines::trim_line(l, *kind)).collect()
            }),
            Step::JoinLines => with_lines(text, |l| vec![l.join(" ")]),
            Step::TabsToSpaces => {
                with_lines(text, |l| l.iter().map(|l| lines::expand_tabs(l)).collect())
            }
            Step::SpacesToTabs { all } => with_lines(text, |l| {
                l.iter().map(|l| lines::spaces_to_tabs(l, *all)).collect()
            }),
            Step::Case { kind } => lines::convert_case(text, *kind),
            Step::Mime { kind } => {
                let out = kind.run(text)?;
                if *kind == MimeOp::SamlDecode {
                    keep_final_newline(text, out)
                } else {
                    out
                }
            }
            Step::Json { kind } => match kind {
                JsonOp::Format => json_format(text, Some(indent))?,
                JsonOp::Minify => json_format(text, None)?,
                JsonOp::SortKeys => keep_final_newline(text, json::sort_keys(text, indent)?),
                JsonOp::Validate => unreachable!("checked"),
            },
            Step::Xml { kind } => match kind {
                XmlOp::PrettyPrint | XmlOp::PrettyPrintAttributes => keep_final_newline(
                    text,
                    xml::pretty_print(text, indent, *kind == XmlOp::PrettyPrintAttributes)?,
                ),
                XmlOp::Linearize => keep_final_newline(text, xml::linearize(text)?),
                XmlOp::Escape => xml::escape(text),
                XmlOp::Unescape => xml::unescape(text),
                _ => unreachable!("checked"),
            },
            Step::Command { command } => {
                match pipe::run(command, env.dir, env.file, text, env.cancel) {
                    Ok(out) => out,
                    Err(RunError::Start(e)) => {
                        return Err(ToolError::new(t!("pipe-start-failed", error = e)));
                    }
                    Err(RunError::Failed(code, stderr)) => {
                        let code = code.map_or_else(|| "?".to_owned(), |c| c.to_string());
                        let message = t!("pipe-failed", code = code);
                        return Err(ToolError::new(if stderr.is_empty() {
                            message
                        } else {
                            format!("{message}\n{stderr}")
                        }));
                    }
                    Err(RunError::Stopped) => return Err(ToolError::new(t!("recipe-stopped"))),
                }
            }
            Step::Plugin {
                plugin,
                transform,
                options,
            } => {
                let runner = env
                    .plugins
                    .ok_or_else(|| ToolError::new(t!("recipe-plugin-needs-plugins")))?;
                runner
                    .run_transform(plugin, transform, text, options, env.cancel)
                    .map_err(ToolError::new)?
            }
            Step::Field(op) => op.apply(text)?,
            Step::Table(job) => {
                match job
                    .run(crate::table::import::Input::Text(text))
                    .map_err(|e| ToolError::new(e.to_string()))?
                {
                    Output::Text(t) => t,
                    Output::Bytes(_) => return Err(ToolError::new(t!("table-binary-result"))),
                }
            }
        })
    }
}

/// What [`Recipe::preview`] got to.
pub struct Preview {
    pub text: Result<String, Failure>,
    /// The command or plugin step the preview stopped before, if it met one.
    pub stopped_at: Option<usize>,
}

impl Recipe {
    pub fn new(name: &str) -> Self {
        Self {
            version: FILE_VERSION,
            name: name.to_owned(),
            id: new_id(name),
            description: String::new(),
            steps: Vec::new(),
            sample: String::new(),
            path: None,
        }
    }

    fn enabled(&self) -> impl Iterator<Item = (usize, &Step)> {
        self.steps
            .iter()
            .enumerate()
            .filter(|(_, s)| s.enabled)
            .map(|(i, s)| (i, &s.op))
    }

    /// The shell commands the switched-on steps run, in order.
    pub fn commands(&self) -> Vec<String> {
        self.enabled()
            .filter_map(|(_, s)| match s {
                Step::Command { command } => Some(command.clone()),
                _ => None,
            })
            .collect()
    }

    /// Identifies the recipe's name and commands, for remembering that the
    /// user allowed them. Changing a command asks again.
    pub fn fingerprint(&self) -> String {
        let mut hash = sha2::Sha256::new();
        hash.update(self.name.as_bytes());
        for c in self.commands() {
            hash.update([0]);
            hash.update(c.as_bytes());
        }
        hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Runs every switched-on step on `text`, in order.
    pub fn run(&self, text: &str, env: &Env) -> Result<String, Failure> {
        let mut text = text.to_owned();
        for (i, step) in self.enabled() {
            text = step.apply(&text, env).map_err(|e| Failure {
                step: i,
                message: e.message,
            })?;
        }
        Ok(text)
    }

    /// The language of the recipe's result `text`, when its last step formats
    /// JSON or XML.
    pub fn result_language(&self, text: &str) -> Option<&'static str> {
        let (_, last) = self.enabled().last()?;
        match last {
            Step::Json {
                kind: JsonOp::SortKeys,
            } => Some("JSON"),
            // Text that isn't JSON was formatted as JavaScript.
            Step::Json {
                kind: JsonOp::Format | JsonOp::Minify,
            } => json::parse(text).is_ok().then_some("JSON"),
            Step::Xml {
                kind: XmlOp::PrettyPrint | XmlOp::PrettyPrintAttributes,
            } => Some("XML"),
            _ => None,
        }
    }

    /// Whether the first step reads a workbook, which needs the file's bytes
    /// rather than its text.
    pub fn wants_bytes(&self) -> bool {
        matches!(
            self.enabled().next(),
            Some((_, Step::Table(job))) if job.read.is_excel()
        )
    }

    /// Like [`Self::run`], for input and output that may be a file's bytes:
    /// a table step reads a workbook from bytes and may write one.
    pub fn run_output(&self, input: Output, env: &Env) -> Result<Output, Failure> {
        let mut data = input;
        for (i, step) in self.enabled() {
            let fail = |message: String| Failure { step: i, message };
            data = match (step, data) {
                (Step::Table(job), d) => {
                    let input = match &d {
                        Output::Text(t) => crate::table::import::Input::Text(t),
                        Output::Bytes(b) => crate::table::import::Input::Bytes(b),
                    };
                    job.run(input).map_err(|e| fail(e.to_string()))?
                }
                (step, d) => {
                    let text = match d {
                        Output::Text(t) => t,
                        Output::Bytes(b) => {
                            String::from_utf8(b).map_err(|_| fail(t!("table-not-utf8")))?
                        }
                    };
                    Output::Text(step.apply(&text, env).map_err(|e| fail(e.message))?)
                }
            };
        }
        Ok(data)
    }

    /// Like [`Self::run`], but stops before the first command or plugin
    /// step instead of running it. The preview of the steps up to and including step `last` (all
    /// of them when `None`): the text as it is after that step.
    pub fn preview_until(&self, text: &str, env: &Env, last: Option<usize>) -> Preview {
        let mut text = text.to_owned();
        for (i, step) in self.enabled() {
            if last.is_some_and(|last| i > last) {
                break;
            }
            if step.is_command() || step.is_plugin() {
                return Preview {
                    text: Ok(text),
                    stopped_at: Some(i),
                };
            }
            match step.apply(&text, env) {
                Ok(t) => text = t,
                Err(e) => {
                    return Preview {
                        text: Err(Failure {
                            step: i,
                            message: e.message,
                        }),
                        stopped_at: None,
                    };
                }
            }
        }
        Preview {
            text: Ok(text),
            stopped_at: None,
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default() + "\n"
    }

    pub fn from_json(text: &str) -> Result<Self, String> {
        let recipe: Recipe = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if recipe.name.trim().is_empty() {
            return Err(t!("recipe-no-name"));
        }
        Ok(recipe)
    }
}

// -------------------------------------------------------------------------
// The recipes folder

/// A new id for a recipe called `name`: the name in lower case with dashes,
/// and four hex digits so two recipes with the same name differ.
pub fn new_id(name: &str) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut slug = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug: String = slug.trim_end_matches('-').chars().take(40).collect();
    let slug = slug.trim_end_matches('-');
    let mut hash = sha2::Sha256::new();
    hash.update(name.as_bytes());
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    hash.update(nanos.to_le_bytes());
    hash.update(COUNTER.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    hash.update(std::process::id().to_le_bytes());
    let digest = hash.finalize();
    let suffix = format!("{:02x}{:02x}", digest[0], digest[1]);
    if slug.is_empty() {
        format!("recipe-{suffix}")
    } else {
        format!("{slug}-{suffix}")
    }
}

/// Gives every recipe without an id, or with one an earlier recipe already
/// has, a new id. Returns the indices of the recipes that changed.
pub fn ensure_ids(recipes: &mut [Recipe]) -> Vec<usize> {
    let mut changed = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (i, r) in recipes.iter_mut().enumerate() {
        if r.id.trim().is_empty() || seen.contains(&r.id) {
            loop {
                r.id = new_id(&r.name);
                if !seen.contains(&r.id) {
                    break;
                }
            }
            changed.push(i);
        }
        seen.insert(r.id.clone());
    }
    changed
}

pub fn recipes_dir() -> Option<PathBuf> {
    crate::settings::config_dir().map(|d| d.join("recipes"))
}

/// The recipe with the id `key`, or else called `key` (exact first, then
/// ignoring case). Commands and shortcuts use ids; the command line takes
/// either.
pub fn find<'a>(recipes: &'a [Recipe], key: &str) -> Option<&'a Recipe> {
    recipes
        .iter()
        .find(|r| !r.id.is_empty() && r.id == key)
        .or_else(|| recipes.iter().find(|r| r.name == key))
        .or_else(|| recipes.iter().find(|r| r.name.eq_ignore_ascii_case(key)))
}

/// Reads every `.json` file in `dir`, sorted by name. The first time (when
/// the folder doesn't exist yet) it is made and the sample recipes are put in
/// it. Returns the recipes and a message for each file that can't be read.
pub fn load_all(dir: &Path) -> (Vec<Recipe>, Vec<String>) {
    if !dir.exists() {
        let _ = install_samples(dir);
    }
    let mut recipes = Vec::new();
    let mut errors = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (recipes, errors);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| Recipe::from_json(&t))
        {
            Ok(mut r) => {
                r.path = Some(path);
                recipes.push(r);
            }
            Err(e) => errors.push(t!(
                "recipe-read-failed",
                path = path.display().to_string(),
                error = e
            )),
        }
    }
    recipes.sort_by_key(|r| r.name.to_lowercase());
    // Recipes from before 2.0.2 (or copied files) get an id, saved back so
    // it stays the same next time.
    for i in ensure_ids(&mut recipes) {
        if let Some(path) = &recipes[i].path
            && let Err(e) = crate::watch::write(path, recipes[i].to_json())
        {
            errors.push(t!(
                "recipe-save-failed",
                path = path.display().to_string(),
                error = e.to_string()
            ));
        }
    }
    (recipes, errors)
}

/// A file name for a new recipe: its name made safe, and not taken yet.
fn file_name_for(dir: &Path, name: &str) -> PathBuf {
    let mut stem: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    while stem.contains("--") {
        stem = stem.replace("--", "-");
    }
    let stem = stem.trim_matches('-');
    let stem = if stem.is_empty() { "recipe" } else { stem };
    let stem: String = stem.chars().take(60).collect();
    let mut path = dir.join(format!("{stem}.json"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stem}-{n}.json"));
        n += 1;
    }
    path
}

/// Writes the recipe to its file, picking a file in `dir` for a new one.
pub fn save(recipe: &mut Recipe, dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = match &recipe.path {
        Some(p) => p.clone(),
        None => file_name_for(dir, &recipe.name),
    };
    crate::watch::write(&path, recipe.to_json()).map_err(|e| {
        t!(
            "recipe-save-failed",
            path = path.display().to_string(),
            error = e.to_string()
        )
    })?;
    recipe.path = Some(path);
    Ok(())
}

/// Puts the recipe files back as `then` had them: writes each of those
/// recipes again and removes the files of recipes added since.
pub fn restore(then: &[Recipe], now: &[Recipe]) -> Result<(), String> {
    let kept: Vec<&Path> = then.iter().filter_map(|r| r.path.as_deref()).collect();
    for r in now {
        if let Some(path) = &r.path
            && !kept.contains(&path.as_path())
            && path.exists()
        {
            std::fs::remove_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    for r in then {
        if let Some(path) = &r.path {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            crate::watch::write(path, r.to_json())
                .map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    Ok(())
}

/// The recipes Ettin Edit starts with, to show what recipes can do.
pub fn samples() -> Vec<Recipe> {
    let recipe = |name: &str, description: &str, steps: Vec<Step>| Recipe {
        description: description.to_owned(),
        steps: steps.into_iter().map(RecipeStep::from).collect(),
        ..Recipe::new(name)
    };
    let replace = |find: &str, with: &str| Step::Replace {
        find: find.into(),
        replace: with.into(),
        regex: true,
        match_case: true,
        whole_word: false,
        extended: false,
    };
    vec![
        recipe(
            "Tidy Whitespace",
            "Removes spaces at line ends and squeezes runs of blank lines into one.",
            vec![
                Step::Trim {
                    kind: TrimKind::Trailing,
                },
                replace(r"\n{3,}", r"\n\n"),
            ],
        ),
        recipe(
            "Unique Sorted Lines",
            "Each line once, sorted, without blank lines.",
            vec![
                Step::RemoveEmptyLines { blank: true },
                Step::SortLines {
                    kind: SortKind::IgnoreCase,
                    descending: false,
                },
                Step::RemoveDuplicates { consecutive: false },
            ],
        ),
        recipe(
            "Count Errors and Warnings",
            "Keeps log lines with ERROR or WARN and counts how often each message appears.",
            vec![
                Step::FilterLines {
                    pattern: r"\b(ERROR|WARN(ING)?)\b".into(),
                    regex: true,
                    match_case: true,
                    keep: true,
                },
                // Drop the time and anything else before the level, so the
                // same message counts once.
                replace(r"^.*?\b(ERROR|WARN(ING)?)\b", "$1"),
                Step::CountDistinct,
            ],
        ),
        recipe(
            "Lines to SQL IN List",
            "Turns one value per line into IN ('a', 'b', 'c').",
            vec![
                Step::Trim {
                    kind: TrimKind::Both,
                },
                Step::RemoveEmptyLines { blank: true },
                replace("'", "''"),
                Step::AffixLines {
                    prefix: "'".into(),
                    suffix: "',".into(),
                    skip_empty: false,
                },
                Step::JoinLines,
                replace(r",[ \t]*$", ""),
                Step::AffixLines {
                    prefix: "IN (".into(),
                    suffix: ")".into(),
                    skip_empty: false,
                },
            ],
        ),
        recipe(
            "CSV to Markdown Table",
            "Converts CSV with a header row to a Markdown table.",
            vec![Step::ConvertTo {
                to: DataFormat::Markdown,
                from: Some(DataFormat::Csv),
            }],
        ),
    ]
}

/// Writes the sample recipes into `dir`.
pub fn install_samples(dir: &Path) -> Result<(), String> {
    for mut r in samples() {
        save(&mut r, dir)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Undo Changes in the Recipes window: edited recipes are written back
    /// and new ones removed.
    #[test]
    fn restore_puts_recipe_files_back() {
        let dir = std::env::temp_dir().join(format!("ettin-restore-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut a = Recipe::new("A");
        save(&mut a, &dir).unwrap();
        let then = vec![a.clone()];
        let mut edited = a.clone();
        edited.description = "changed".into();
        save(&mut edited, &dir).unwrap();
        let mut b = Recipe::new("B");
        save(&mut b, &dir).unwrap();
        restore(&then, &[edited, b.clone()]).unwrap();
        let (list, errors) = load_all(&dir);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].description, "");
        assert!(!b.path.unwrap().exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn run(steps: Vec<Step>, text: &str) -> String {
        let r = Recipe {
            steps: steps.into_iter().map(RecipeStep::from).collect(),
            ..Recipe::new("t")
        };
        r.run(text, &Env::default()).unwrap()
    }

    #[test]
    fn file_format_reads_back() {
        let mut r = samples().remove(3);
        r.steps[1].enabled = false;
        let json = r.to_json();
        assert!(json.contains(r#""op": "affix_lines""#), "{json}");
        assert!(json.contains(r#""enabled": false"#));
        assert_eq!(Recipe::from_json(&json).unwrap(), r);
    }

    #[test]
    fn hand_written_files_use_defaults() {
        let text = r#"{"name": "x", "steps": [
            {"op": "replace", "find": "a"},
            {"op": "sort_lines"},
            {"op": "number_lines"},
            {"op": "filter_lines", "pattern": "b"}
        ]}"#;
        let r = Recipe::from_json(text).unwrap();
        assert_eq!(r.version, FILE_VERSION);
        assert!(r.steps.iter().all(|s| s.enabled));
        assert_eq!(r.run("b a\nc\n", &Env::default()).unwrap(), "1. b \n");
        assert!(Recipe::from_json(r#"{"name": " "}"#).is_err());
        assert!(Recipe::from_json(r#"{"name": "x", "steps": [{"op": "nope"}]}"#).is_err());
    }

    #[test]
    fn samples_do_what_they_say() {
        let s = samples();
        let env = Env::default();
        assert_eq!(s[0].run("a  \n\n\n\nb\t\n", &env).unwrap(), "a\n\nb\n");
        assert_eq!(s[1].run("b\n\na\nB\nb\n", &env).unwrap(), "a\nB\nb\n");
        assert_eq!(
            s[2].run("10:00 ERROR one\nok\n10:01 ERROR one\nWARN two\n", &env)
                .unwrap(),
            "2\tERROR one\n1\tWARN two\n"
        );
        assert_eq!(
            s[3].run(" o'brien \n\nsmith\n", &env).unwrap(),
            "IN ('o''brien', 'smith')\n"
        );
        assert!(s[4].run("a,b\n1,2\n", &env).unwrap().starts_with("| a"));
    }

    #[test]
    fn replace_uses_find_options() {
        let step = |find: &str, replace: &str, regex, whole_word| Step::Replace {
            find: find.into(),
            replace: replace.into(),
            regex,
            match_case: false,
            whole_word,
            extended: false,
        };
        assert_eq!(
            run(vec![step("cat", "dog", false, true)], "Cat cats"),
            "dog cats"
        );
        assert_eq!(
            run(
                vec![step(r"(\w+)@(\w+)", "$2 at $1", true, false)],
                "me@home"
            ),
            "home at me"
        );
        // Line breaks match `\r\n` as well, as in the find bar.
        assert_eq!(run(vec![step(r"\r\n", ",", true, false)], "a\nb"), "a,b");
    }

    #[test]
    fn line_steps_keep_the_final_line_break() {
        let sort = Step::SortLines {
            kind: SortKind::Lexical,
            descending: true,
        };
        assert_eq!(run(vec![sort.clone()], "a\nc\nb\n"), "c\nb\na\n");
        assert_eq!(run(vec![sort], "a\nb"), "b\na");
        assert_eq!(run(vec![Step::JoinLines], "a\nb\n"), "a b\n");
        assert_eq!(run(vec![Step::ReverseLines], ""), "");
        assert_eq!(run(vec![Step::CountDistinct], ""), "");
    }

    #[test]
    fn switched_off_steps_are_skipped_and_errors_name_the_step() {
        let mut r = Recipe::new("t");
        r.steps.push(
            Step::Case {
                kind: CaseKind::Upper,
            }
            .into(),
        );
        r.steps.push(RecipeStep {
            op: Step::ReverseLines,
            enabled: false,
        });
        r.steps.push(
            Step::Xml {
                kind: XmlOp::Linearize,
            }
            .into(),
        );
        assert_eq!(
            r.run("<a>\n <b/>\n</a>", &Env::default()).unwrap(),
            "<A><B/></A>"
        );
        let err = r.run("<a>", &Env::default()).unwrap_err();
        assert_eq!(err.step, 2);
        r.steps.push(
            Step::Xml {
                kind: XmlOp::XslTransform,
            }
            .into(),
        );
        assert_eq!(r.run("<a/>", &Env::default()).unwrap_err().step, 3);
    }

    #[test]
    fn a_recipe_that_ends_by_formatting_names_the_language() {
        let mut r = Recipe::new("t");
        assert_eq!(r.result_language("{}"), None);
        r.steps.push(Step::ReverseLines.into());
        assert_eq!(r.result_language("{}"), None);
        let format = Step::Json {
            kind: JsonOp::Format,
        };
        r.steps.push(format.into());
        assert_eq!(r.result_language("{}"), Some("JSON"));
        // Formatted as JavaScript.
        assert_eq!(r.result_language("let a = 1;"), None);
        let pretty = Step::Xml {
            kind: XmlOp::PrettyPrint,
        };
        r.steps.push(pretty.into());
        assert_eq!(r.result_language("<a/>"), Some("XML"));
        // A step that is switched off doesn't count, and only the last
        // step does.
        r.steps[2].enabled = false;
        assert_eq!(r.result_language("{}"), Some("JSON"));
        r.steps.push(Step::JoinLines.into());
        assert_eq!(r.result_language("{}"), None);
    }

    #[test]
    fn preview_stops_before_commands() {
        let mut r = Recipe::new("t");
        r.steps.push(
            Step::Case {
                kind: CaseKind::Upper,
            }
            .into(),
        );
        r.steps.push(
            Step::Command {
                command: "rm -rf /nothing".into(),
            }
            .into(),
        );
        r.steps.push(Step::ReverseLines.into());
        let p = r.preview_until("a\nb", &Env::default(), None);
        assert_eq!(p.text.unwrap(), "A\nB");
        assert_eq!(p.stopped_at, Some(1));
        assert_eq!(r.commands(), vec!["rm -rf /nothing".to_owned()]);
        let before = r.fingerprint();
        r.steps[1].op = Step::Command {
            command: "true".into(),
        };
        assert_ne!(r.fingerprint(), before);
    }

    #[test]
    fn preview_after_a_step_matches_running_the_steps_before_it() {
        let steps = [
            Step::Case {
                kind: CaseKind::Upper,
            },
            Step::ReverseLines,
            Step::AffixLines {
                prefix: "> ".into(),
                suffix: String::new(),
                skip_empty: true,
            },
            Step::RemoveEmptyLines { blank: true },
        ];
        let mut r = Recipe::new("t");
        r.steps = steps.iter().cloned().map(RecipeStep::from).collect();
        // A switched-off step is skipped in both.
        r.steps[1].enabled = false;
        let text = "one\n\ntwo\nthree";
        for n in 0..steps.len() {
            let mut first = Recipe::new("first");
            first.steps = r.steps[..=n].to_vec();
            let after = r.preview_until(text, &Env::default(), Some(n));
            assert_eq!(
                after.text.unwrap(),
                first.run(text, &Env::default()).unwrap()
            );
        }
        assert_eq!(
            r.preview_until(text, &Env::default(), None).text.unwrap(),
            r.run(text, &Env::default()).unwrap()
        );
    }

    #[test]
    fn sample_text_is_saved_with_the_recipe() {
        let mut r = Recipe::new("Sample");
        assert!(!r.to_json().contains("\"sample\":"));
        r.sample = "{\"id\": 1}".into();
        let back = Recipe::from_json(&r.to_json()).unwrap();
        assert_eq!(back.sample, r.sample);
    }

    struct Upper;

    impl crate::plugins::headless::PluginTransforms for Upper {
        fn run_transform(
            &self,
            plugin: &str,
            transform: &str,
            text: &str,
            options: &serde_json::Map<String, serde_json::Value>,
            _: Option<&AtomicBool>,
        ) -> Result<String, String> {
            match (plugin, transform) {
                ("caps", "upper") => Ok(text.to_uppercase()
                    + options.get("mark").and_then(|m| m.as_str()).unwrap_or("")),
                _ => Err(format!("no {plugin}/{transform}")),
            }
        }
    }

    #[test]
    fn plugin_steps_run_through_the_runner() {
        let mut options = serde_json::Map::new();
        options.insert("mark".into(), "!".into());
        let step = Step::Plugin {
            plugin: "caps".into(),
            transform: "upper".into(),
            options,
        };
        let json = serde_json::to_string(&step).unwrap();
        assert_eq!(
            json,
            r#"{"op":"plugin","plugin":"caps","transform":"upper","options":{"mark":"!"}}"#
        );
        let mut r = Recipe::new("Caps");
        r.steps = vec![step.into(), Step::ReverseLines.into()];
        // Without plugins, the step fails and says why.
        assert!(r.run("a\nb", &Env::default()).is_err());
        let env = Env {
            plugins: Some(&Upper),
            ..Default::default()
        };
        assert_eq!(r.run("a\nb", &env).unwrap(), "B!\nA");
        // The preview stops before it.
        let p = r.preview_until("a\nb", &env, None);
        assert_eq!(p.stopped_at, Some(0));
        let empty: Step =
            serde_json::from_str(r#"{"op":"plugin","plugin":"","transform":"x"}"#).unwrap();
        assert!(empty.check().is_err());
    }

    #[cfg(unix)]
    #[test]
    fn command_steps_run() {
        let r = Recipe {
            steps: vec![
                Step::Command {
                    command: "sort".into(),
                }
                .into(),
                Step::Case {
                    kind: CaseKind::Upper,
                }
                .into(),
            ],
            ..Recipe::new("t")
        };
        assert_eq!(r.run("b\na\n", &Env::default()).unwrap(), "A\nB\n");
    }

    #[test]
    fn folder_round_trip() {
        let dir = std::env::temp_dir().join(format!("ettin-recipes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (list, errors) = load_all(&dir);
        assert!(errors.is_empty());
        assert_eq!(list.len(), samples().len());
        std::fs::write(dir.join("broken.json"), "{").unwrap();
        let mut mine = Recipe::new("Tidy Whitespace");
        save(&mut mine, &dir).unwrap();
        assert!(
            mine.path
                .as_ref()
                .unwrap()
                .ends_with("tidy-whitespace-2.json")
        );
        let (list, errors) = load_all(&dir);
        assert_eq!(errors.len(), 1);
        assert_eq!(list.len(), samples().len() + 1);
        assert!(find(&list, "unique sorted lines").is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A recipe file written by 2.0.0: no id, and the old Convert step.
    const OLD_FILE: &str = r#"{
  "version": 1,
  "name": "Csv To Json",
  "steps": [
    { "op": "convert", "from": "Csv", "to": "Json" }
  ]
}"#;

    #[test]
    fn old_recipe_files_still_run() {
        let r = Recipe::from_json(OLD_FILE).unwrap();
        assert!(r.id.is_empty());
        let out = r.run("a,b\n1,2\n", &Env::default()).unwrap();
        assert_eq!(
            out,
            "[\n    {\n        \"a\": 1,\n        \"b\": 2\n    }\n]\n"
        );
    }

    #[test]
    fn convert_to_detects_or_reads_as() {
        let detect = Step::ConvertTo {
            to: DataFormat::Yaml,
            from: None,
        };
        assert_eq!(run(vec![detect.clone()], "{\"a\": 1}\n"), "a: 1\n");
        let r = Recipe {
            steps: vec![detect.into()],
            ..Recipe::new("t")
        };
        assert!(r.run("not data at all", &Env::default()).is_err());
        let forced = Step::ConvertTo {
            to: DataFormat::Json,
            from: Some(DataFormat::Yaml),
        };
        assert_eq!(run(vec![forced], "a: 1\n"), "{\n    \"a\": 1\n}\n");
        // Without `from` the file leaves it out.
        let json = serde_json::to_string(&RecipeStep::from(Step::ConvertTo {
            to: DataFormat::Toml,
            from: None,
        }))
        .unwrap();
        assert_eq!(json, r#"{"op":"convert_to","to":"Toml"}"#);
        assert!(
            Step::ConvertTo {
                to: DataFormat::Json,
                from: Some(DataFormat::Json)
            }
            .check()
            .is_err()
        );
    }

    #[test]
    fn ids_are_made_once_and_survive_renaming() {
        let id = new_id("Clean API dump!");
        assert!(id.starts_with("clean-api-dump-"), "{id}");
        assert_eq!(id.len(), "clean-api-dump-".len() + 4);
        assert!(new_id("…").starts_with("recipe-"));

        let dir = std::env::temp_dir().join(format!("ettin-recipe-ids-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("old.json"), OLD_FILE).unwrap();
        // A copied file has the same id as the original.
        let (list, errors) = load_all(&dir);
        assert!(errors.is_empty(), "{errors:?}");
        let id = list[0].id.clone();
        assert!(id.starts_with("csv-to-json-"));
        std::fs::copy(dir.join("old.json"), dir.join("copy.json")).unwrap();
        // Saved back: loading again gives the same id.
        let (list, _) = load_all(&dir);
        assert_eq!(list.len(), 2);
        assert!(list.iter().any(|r| r.id == id));
        assert_ne!(list[0].id, list[1].id);

        let mut r = list.into_iter().find(|r| r.id == id).unwrap();
        r.name = "Renamed".into();
        save(&mut r, &dir).unwrap();
        let (list, _) = load_all(&dir);
        let found = find(&list, &id).unwrap();
        assert_eq!(found.name, "Renamed");
        assert_eq!(find(&list, "renamed").unwrap().id, id);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
