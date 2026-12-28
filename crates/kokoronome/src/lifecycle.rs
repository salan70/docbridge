use crate::{
    output::DiagnosticCode,
    paths::{self, under},
};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    fmt,
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
const NAME: &[u8] = b"kokoronome";
const CONFIG: &str = "kokoronome.config.json";
const RECORD: &str = ".kokoronome-owned.json";
const SKILL_DIRS: [&str; 2] = [".agents/skills/kokoronome", ".claude/skills/kokoronome"];
const SKILL: &str = "---\nname: kokoronome\ndescription: Maintain explicit documentation-to-code links.\n---\n\nUse `kokoronome docs` and `kokoronome docs list` for authoritative guidance.\nUse `kokoronome validate`, `kokoronome links`, and `kokoronome unlinked` to inspect explicit links.\n`kokoronome` must be on `PATH`. If it is not, look for how the project provides the CLI, such as through a wrapper script, before reporting Kokoronome unavailable.\nRead the relevant documentation and code before editing. Validation checks structural links; assess semantic consistency yourself.\n";
#[derive(Default)]
pub struct InitOptions {
    pub dry_run: bool,
    pub yes: bool,
    pub force: bool,
    pub claude: bool,
}
pub struct Outcome {
    pub stdout: String,
    pub stderr: String,
    pub code: i32,
}
fn outcome(result: Result<String, String>) -> Outcome {
    match result {
        Ok(stdout) => Outcome {
            stdout,
            stderr: String::new(),
            code: 0,
        },
        Err(stderr) => Outcome {
            stdout: String::new(),
            stderr,
            code: 1,
        },
    }
}
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn relative(path: &str) -> Result<(), String> {
    crate::config::validate_path(path)
}
/// A fixed list of common source-file extensions init proposes as code.
/// Discovery reads matching files as text for link targets; there is no
/// language-specific parsing. Binary, asset, lock, and generated extensions
/// are never proposed; init reports the extensions it skipped.
const CODE_EXTENSIONS: &[&str] = &[
    ".bash", ".c", ".cc", ".cjs", ".clj", ".cljc", ".cljs", ".cpp", ".cs", ".cts", ".cxx", ".dart",
    ".erl", ".ex", ".exs", ".fish", ".go", ".gradle", ".groovy", ".h", ".hh", ".hpp", ".hrl",
    ".hs", ".hxx", ".java", ".jl", ".js", ".jsx", ".kt", ".kts", ".lhs", ".lua", ".m", ".mjs",
    ".ml", ".mli", ".mm", ".mts", ".nim", ".php", ".pl", ".pm", ".ps1", ".py", ".r", ".rb", ".rs",
    ".sbt", ".scala", ".sh", ".sql", ".svelte", ".swift", ".tf", ".ts", ".tsx", ".vue", ".zig",
    ".zsh",
];
const TEMP_PREFIX: &str = ".kokoronome-tmp-";
/// Whether `name` has the exact shape of a [`replace`] temporary file,
/// `.kokoronome-tmp-<process>-<time>-<serial>` in decimal. Such a file is a
/// leftover of an interrupted write and holds no user data.
fn is_temp(name: &str) -> bool {
    name.strip_prefix(TEMP_PREFIX).is_some_and(|rest| {
        let parts: Vec<_> = rest.split('-').collect();
        parts.len() == 3
            && parts
                .iter()
                .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    })
}
fn is_regular(metadata: &fs::Metadata) -> bool {
    !paths::is_link(metadata) && metadata.is_file()
}
/// Whether `path` is a real directory holding nothing but leftover temporary
/// files, such as one left by deinit or by an interrupted init.
fn holds_no_user_data(path: &Path) -> Result<bool, String> {
    let error = |e: std::io::Error| format!("{}: {e}", path.display());
    match fs::symlink_metadata(path) {
        Ok(m) if !paths::is_link(&m) && m.is_dir() => {}
        Ok(_) => return Ok(false),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(error(e)),
    }
    for entry in fs::read_dir(path).map_err(error)? {
        let entry = entry.map_err(error)?;
        let leftover = entry.file_name().to_str().is_some_and(is_temp)
            && fs::symlink_metadata(entry.path()).is_ok_and(|m| is_regular(&m));
        if !leftover {
            return Ok(false);
        }
    }
    Ok(true)
}
/// Removals of the leftover temporary files under `dir` among the walked `files`.
/// A file the ownership `record` lists is never a leftover; its hash decides.
fn leftovers(
    root: &Path,
    files: &[String],
    dir: &str,
    record: Option<&BTreeMap<String, String>>,
) -> Result<Vec<Change>, String> {
    let recorded = |f: &str| {
        f.strip_prefix(dir)
            .and_then(|rest| rest.strip_prefix('/'))
            .is_some_and(|name| record.is_some_and(|r| r.contains_key(name)))
    };
    files
        .iter()
        .filter(|f| under(f, dir) && f.rsplit('/').next().is_some_and(is_temp) && !recorded(f))
        .map(|f| {
            Ok(Change {
                path: f.clone(),
                before: Some(paths::read(root, f)?),
                after: None,
            })
        })
        .collect()
}
fn owned(root: &Path, dir: &str) -> Result<Option<BTreeMap<String, String>>, String> {
    let marker = format!("{dir}/{RECORD}");
    let Some(bytes) = paths::read_optional(root, &marker)? else {
        return Ok(None);
    };
    let record: BTreeMap<String, String> = serde_json::from_slice(&bytes)
        .map_err(|e| format!("invalid ownership record {marker}: {e}"))?;
    if record.is_empty() {
        return Err(format!("empty ownership record: {marker}"));
    }
    for (name, digest) in &record {
        relative(name)?;
        if name == RECORD || digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("invalid ownership entry: {name}"));
        }
        paths::resolve(root, &format!("{dir}/{name}"))?;
    }
    Ok(Some(record))
}
/// The remedy for lifecycle paths that cross links the managed layout cannot
/// use: ancestor links must resolve inside the project, and the Skill
/// directory and its contents must be real.
const LINK_GUIDANCE: &str = "links to a managed Skill must stay inside the project; move the shared skills directory inside the project or remove the link — see kokoronome docs show configuration";
/// Resolve `spelled` — a link target joined to a canonical parent — the way
/// the filesystem does: each existing component is canonicalized in order and
/// `..` applies to that resolved prefix, never to a link's spelled location.
/// The missing tail is kept only while it holds no `..`, which could cross a
/// link the filesystem would resolve first; the link then has no dependable
/// resolution and `None` is returned. `depth` bounds nested dangling links.
fn resolve_spelled(spelled: &Path, depth: u32) -> Result<Option<PathBuf>, String> {
    if depth == 0 {
        return Err(format!(
            "too many links while resolving {}",
            spelled.display()
        ));
    }
    let mut resolved = PathBuf::new();
    let mut tail = Vec::new();
    for component in spelled.components() {
        match component {
            Component::CurDir => {}
            Component::Prefix(_) | Component::RootDir => resolved.push(component.as_os_str()),
            Component::ParentDir if tail.is_empty() => {
                resolved.pop();
            }
            Component::Normal(name) if tail.is_empty() => {
                resolved.push(name);
                let metadata = match fs::symlink_metadata(&resolved) {
                    Ok(metadata) => metadata,
                    Err(e) if e.kind() == ErrorKind::NotFound => {
                        resolved.pop();
                        tail.push(component);
                        continue;
                    }
                    Err(e) => return Err(format!("{}: {e}", resolved.display())),
                };
                resolved = match fs::canonicalize(&resolved) {
                    Ok(canonical) => canonical,
                    Err(e) if e.kind() == ErrorKind::NotFound && paths::is_link(&metadata) => {
                        // A link to a missing target: its spelled target is
                        // resolved the same way, against the canonical parent.
                        let target = fs::read_link(&resolved)
                            .map_err(|e| format!("{}: {e}", resolved.display()))?;
                        resolved.pop();
                        let nested = if target.is_absolute() {
                            target
                        } else {
                            resolved.join(&target)
                        };
                        let Some(hopped) = resolve_spelled(&nested, depth - 1)? else {
                            return Ok(None);
                        };
                        hopped
                    }
                    Err(e) => return Err(format!("{}: {e}", resolved.display())),
                };
            }
            missing @ (Component::ParentDir | Component::Normal(_)) => tail.push(missing),
        }
    }
    if tail.iter().any(|c| matches!(c, Component::ParentDir)) {
        return Ok(None);
    }
    for component in tail {
        if let Component::Normal(name) = component {
            resolved.push(name);
        }
    }
    Ok(Some(resolved))
}
/// Error for a `link` that resolves outside `root`, naming the component.
fn outside(root: &Path, link: &Path) -> String {
    let name = link.strip_prefix(root).unwrap_or(link).to_string_lossy();
    format!("{name} resolves outside the project root; {LINK_GUIDANCE}")
}
/// Error for a `link` that cannot be resolved inside `root`, naming the
/// component.
fn unresolvable(root: &Path, link: &Path) -> String {
    let name = link.strip_prefix(root).unwrap_or(link).to_string_lossy();
    format!("{name} cannot be resolved inside the project root; {LINK_GUIDANCE}")
}
/// Error for a requested `component` whose spelling differs from its
/// directory entry, naming the requested component.
fn misspelled(root: &Path, component: &Path) -> String {
    let name = component
        .strip_prefix(root)
        .unwrap_or(component)
        .to_string_lossy();
    format!("{name} does not match the directory entry spelling; {LINK_GUIDANCE}")
}
/// Canonicalize `path` under the canonical `root`, resolving existing link
/// components only while the resolved location stays inside `root`, so writes
/// and removals never leave the project. Every existing requested component
/// must match its directory entry exactly, even on case-folding file systems,
/// before a link is followed or a name is converted to its canonical target;
/// missing components are kept as spelled. The error names the offending
/// component.
fn canonical_inside(root: &Path, path: &Path) -> Result<PathBuf, String> {
    let mut resolved = root.to_path_buf();
    let mut tail: Vec<OsString> = Vec::new();
    for component in path
        .strip_prefix(root)
        .map_err(|_| format!("{}: cannot resolve", path.display()))?
        .components()
    {
        let Component::Normal(name) = component else {
            continue;
        };
        if !tail.is_empty() {
            tail.push(name.to_os_string());
            continue;
        }
        // `resolved` is canonical where it exists, so a directory entry is the
        // real spelling; a missing location cannot hold the rest either.
        let exact = match fs::read_dir(&resolved) {
            Ok(entries) => entries
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| format!("{}: {e}", resolved.display()))?
                .iter()
                .any(|entry| entry.file_name() == name),
            Err(e) if e.kind() == ErrorKind::NotFound => {
                tail.push(name.to_os_string());
                continue;
            }
            Err(e) => return Err(format!("{}: {e}", resolved.display())),
        };
        resolved.push(name);
        let metadata = match fs::symlink_metadata(&resolved) {
            Ok(metadata) => metadata,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                resolved.pop();
                tail.push(name.to_os_string());
                continue;
            }
            Err(e) => return Err(format!("{}: {e}", resolved.display())),
        };
        if !exact {
            return Err(misspelled(root, &resolved));
        }
        if !paths::is_link(&metadata) {
            continue;
        }
        let link = resolved.clone();
        resolved = match fs::canonicalize(&link) {
            Ok(canonical) => canonical,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                // A link to a missing target: resolve its spelled target in
                // filesystem order against the canonical parent, then keep
                // resolving. Comparing canonicalized paths also keeps absolute
                // targets through an alias (`/tmp` versus `/private/tmp`,
                // `C:` versus `\\?\C:`) inside the root.
                let target =
                    fs::read_link(&link).map_err(|e| format!("{}: {e}", link.display()))?;
                let parent = fs::canonicalize(link.parent().ok_or("missing parent")?)
                    .map_err(|e| format!("{}: {e}", link.display()))?;
                let spelled = if target.is_absolute() {
                    target
                } else {
                    parent.join(&target)
                };
                let Some(hopped) = resolve_spelled(&spelled, 64)? else {
                    return Err(unresolvable(root, &link));
                };
                hopped
            }
            Err(e) => return Err(format!("{}: {e}", link.display())),
        };
        if !resolved.starts_with(root) {
            return Err(outside(root, &link));
        }
    }
    for name in tail {
        resolved.push(name);
    }
    Ok(resolved)
}
/// Resolve a requested Skill directory to the canonical root-relative
/// directory it names: existing ancestor components may be links whose target
/// stays inside `root`, but the Skill directory itself may not be a link.
/// Two requested directories resolving to the same result share one Skill.
fn effective_dir(root: &Path, dir: &str) -> Result<String, String> {
    let absolute = root.join(dir);
    if fs::symlink_metadata(&absolute)
        .map(|m| paths::is_link(&m))
        .unwrap_or(false)
    {
        return Err(format!(
            "{dir} is a link: the Skill directory itself must be a real directory; {LINK_GUIDANCE}"
        ));
    }
    let resolved = canonical_inside(root, &absolute)?;
    let mut effective = String::new();
    for component in resolved
        .strip_prefix(root)
        .map_err(|_| outside(root, &resolved))?
        .components()
    {
        let Some(name) = component.as_os_str().to_str() else {
            return Err(format!("non-UTF-8 path: {}", resolved.display()));
        };
        if !effective.is_empty() {
            effective.push('/');
        }
        effective.push_str(name);
    }
    Ok(effective)
}
/// Map requested Skill directories to their canonical root-relative forms,
/// deduplicated so a shared directory is managed exactly once.
fn effective_dirs<'a>(
    root: &Path,
    dirs: impl IntoIterator<Item = &'a str>,
) -> Result<Vec<String>, String> {
    let mut effective = Vec::new();
    for dir in dirs {
        let dir = effective_dir(root, dir)?;
        if !effective.contains(&dir) {
            effective.push(dir);
        }
    }
    Ok(effective)
}
/// The proposal entry covering `file`: its outermost ancestor directory
/// under which the walk skipped nothing, or `file` itself when every
/// ancestor covers a skipped entry. `root` permits "." for root-level
/// files. A proposed directory makes each of its descendants relevant
/// during validation, which reports every entry the walk skipped, so an
/// ancestor covering one falls back to narrower directories and finally
/// to the file itself.
fn proposed<'a>(file: &'a str, skipped: &[paths::Skipped], root: bool) -> &'a str {
    file.match_indices('/')
        .map(|(i, _)| &file[..i])
        .chain(root.then_some("."))
        .find(|dir| {
            !skipped
                .iter()
                .any(|s| *dir == "." || s.path == *dir || s.path.starts_with(&format!("{dir}/")))
        })
        .unwrap_or(file)
}
/// Plans the installation once and applies that plan. Without `yes`, `confirm`
/// sees the plan first and decides whether to apply it.
pub fn init(root: &Path, options: &InitOptions, confirm: &mut dyn FnMut(&str) -> bool) -> Outcome {
    outcome((|| {
        let root = fs::canonicalize(root).map_err(|e| e.to_string())?;
        let (mut report, steps) = plan_init(&root, options)?;
        let inspection = format!("{report}Inspection only; no changes. Pass --yes to apply.\n");
        if options.dry_run || !(options.yes || confirm(&inspection)) {
            return Ok(inspection);
        }
        apply(&root, &steps)?;
        report.push_str("Initialization complete.\n");
        Ok(report)
    })())
}
/// Plan the installation under the canonical `root`: the report to show and the
/// steps to apply in order. Nothing is written.
fn plan_init(root: &Path, options: &InitOptions) -> Result<(String, Vec<Step>), String> {
    let found = paths::walk(root, &|_| true)?;
    let mut requested = vec![SKILL_DIRS[0]];
    if options.claude {
        requested.push(SKILL_DIRS[1]);
    }
    let dirs = effective_dirs(root, requested)?;
    // A link inside the managed Skill directory itself is never followed.
    for skipped in &found.skipped {
        if skipped.code == DiagnosticCode::UnsafePath
            && dirs.iter().any(|d| under(&skipped.path, d))
        {
            return Err(format!(
                "{} is a link inside the managed Skill directory; {LINK_GUIDANCE}",
                skipped.path
            ));
        }
    }
    let mut extensions = BTreeSet::new();
    let mut paths = BTreeSet::new();
    let mut docs = BTreeSet::new();
    let mut skipped_exts = BTreeMap::<String, usize>::new();
    for file in &found.files {
        if file.starts_with('.') || file == CONFIG || dirs.iter().any(|d| under(file, d)) {
            continue;
        }
        if file.ends_with(".md") {
            // A directory stands in for its Markdown files: every Markdown
            // file under it is included. Root-level files stay literal
            // entries because "." is a discovery root, not a docs tree.
            docs.insert(proposed(file, &found.skipped, false).to_string());
        } else if let Some(ext) = Path::new(file)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| format!(".{e}"))
        {
            if CODE_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()) {
                extensions.insert(ext);
                paths.insert(proposed(file, &found.skipped, true).to_string());
            } else {
                *skipped_exts.entry(ext).or_insert(0) += 1;
            }
        }
    }
    // "." already covers its child directories.
    if paths.contains(".") {
        paths.retain(|p| p == ".");
    }
    let config = serde_json::to_vec_pretty(&serde_json::json!({"include":{"code":{"paths":paths,"extensions":extensions},"docs":docs}})).map_err(|e| e.to_string())?;
    let mut changes = Vec::new();
    let mut report = format!(
        "Root: {}\nCandidate configuration:\n{}\n",
        root.display(),
        String::from_utf8_lossy(&config)
    );
    if extensions.is_empty() {
        report.push_str("No code files proposed.\n");
    }
    if !skipped_exts.is_empty() {
        let mut ranked: Vec<_> = skipped_exts.into_iter().collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let shown: Vec<String> = ranked
            .iter()
            .take(5)
            .map(|(ext, count)| {
                format!("{ext} ({count} file{})", if *count == 1 { "" } else { "s" })
            })
            .collect();
        let mut list = shown.join(", ");
        if ranked.len() > 5 {
            list.push_str(&format!(", and {} more", ranked.len() - 5));
        }
        report.push_str(&format!(
                "Skipped extensions: {list}. Add an extension to include.code.extensions by hand to cover these files.\n"
            ));
    }
    for skipped in &found.skipped {
        report.push_str(&format!(
            "Skipped during discovery: {} ({})\n",
            skipped.path, skipped.reason
        ));
    }
    if paths::read_optional(root, CONFIG)?.is_some() {
        report.push_str("Preserve existing configuration (including with --force).\n");
    } else {
        changes.push(Change {
            path: CONFIG.into(),
            before: None,
            after: Some(config),
        });
    }
    for dir in &dirs {
        let record = owned(root, dir)?;
        let stale = leftovers(root, &found.files, dir, record.as_ref())?;
        // A directory that holds no user data is treated as absent.
        let present =
            paths::exists(root, dir)? && !holds_no_user_data(&paths::resolve(root, dir)?)?;
        if present && record.is_none() {
            return Err(format!("unmanaged skill conflict: {dir}; Kokoronome did not install it, so move or delete it, then run kokoronome init again"));
        }
        let skill = format!("{dir}/SKILL.md");
        let existing = paths::read_optional(root, &skill)?;
        if existing.is_some() && !record.as_ref().is_some_and(|r| r.contains_key("SKILL.md")) {
            return Err(format!("unowned skill file: {skill}"));
        }
        if existing.is_some() && !options.force {
            report.push_str(&format!(
                "Preserve managed skill {dir}; --force permits replacement.\n"
            ));
        } else {
            let digest = hash(SKILL.as_bytes());
            let mut record = record.unwrap_or_default();
            let changed = changes.len();
            // The record goes first, so a rerun after a failed skill write
            // still recognizes the directory as owned and finishes the install.
            if record.get("SKILL.md") != Some(&digest) {
                record.insert("SKILL.md".into(), digest);
                let marker = format!("{dir}/{RECORD}");
                changes.push(Change {
                    before: paths::read_optional(root, &marker)?,
                    path: marker,
                    after: Some(serde_json::to_vec_pretty(&record).map_err(|e| e.to_string())?),
                });
            }
            if existing.as_deref() != Some(SKILL.as_bytes()) {
                changes.push(Change {
                    path: skill,
                    before: existing,
                    after: Some(SKILL.as_bytes().to_vec()),
                });
            }
            if changes.len() == changed {
                report.push_str(&format!("Managed skill already current: {dir}\n"));
            } else {
                report.push_str(&format!("Install managed skill: {dir}\n"));
            }
        }
        for leftover in stale {
            report.push_str(&format!(
                "Remove leftover temporary file: {}\n",
                leftover.path
            ));
            changes.push(leftover);
        }
    }
    Ok((report, changes.into_iter().map(Step::File).collect()))
}

/// Write (`after` is `Some`) or remove one file whose content is still `before`.
#[derive(Debug)]
struct Change {
    path: String,
    before: Option<Vec<u8>>,
    after: Option<Vec<u8>>,
}
#[derive(Debug)]
enum Step {
    File(Change),
    /// Remove a directory if it is empty when the step runs.
    Directory(String),
}
impl Step {
    fn path(&self) -> &str {
        match self {
            Step::File(change) => &change.path,
            Step::Directory(dir) => dir,
        }
    }
}
#[derive(Debug)]
pub struct RemovalPlan {
    pub root: PathBuf,
    pub preserved: Vec<String>,
    pub references: Vec<String>,
    /// Applied in order; see [`plan_deinit`].
    steps: Vec<Step>,
    /// Advisory entries that were not inspected (links, unreadable files).
    skipped: Vec<String>,
    /// Reasons the cleanup cannot be complete; apply then exits nonzero.
    incomplete: Vec<String>,
}
impl fmt::Display for RemovalPlan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Removal root: {}", self.root.display())?;
        for step in &self.steps {
            match step {
                Step::File(Change {
                    path,
                    after: Some(_),
                    ..
                }) => writeln!(f, "Rewrite annotations: {path}")?,
                Step::File(Change { path, .. }) => writeln!(f, "Remove: {path}")?,
                Step::Directory(dir) => writeln!(f, "Remove directory if empty: {dir}")?,
            }
        }
        for p in &self.preserved {
            writeln!(f, "Preserve/manual review: {p}")?;
        }
        for r in &self.references {
            writeln!(f, "Manual reference cleanup: {r}")?;
        }
        for s in &self.skipped {
            writeln!(f, "Not inspected (advisory scan): {s}")?;
        }
        for i in &self.incomplete {
            writeln!(f, "Incomplete; manual review required: {i}")?;
        }
        if !self.incomplete.is_empty() {
            writeln!(
                f,
                "Cleanup will be reported as incomplete (nonzero exit) after applying this plan."
            )?;
        }
        write!(
            f,
            "Confirm this exact plan before applying.\n{}",
            uninstall_guidance()
        )
    }
}
pub fn uninstall_guidance() -> &'static str {
    "The CLI is not removed. Remove it the way it was installed: downloaded executable: delete the file; Nix: inspect nix profile list, then nix profile remove <verified-entry>; cargo install: cargo uninstall kokoronome.\n"
}
pub fn plan_deinit(root: &Path) -> Result<RemovalPlan, String> {
    let root = fs::canonicalize(root).map_err(|e| e.to_string())?;
    let dirs = effective_dirs(&root, SKILL_DIRS)?;
    let mut plan = RemovalPlan {
        root,
        preserved: Vec::new(),
        references: Vec::new(),
        steps: Vec::new(),
        skipped: Vec::new(),
        incomplete: Vec::new(),
    };
    let mut config_removal = None;
    let config = if paths::exists(&plan.root, CONFIG)? {
        match paths::read(&plan.root, CONFIG) {
            Ok(bytes) => {
                config_removal = Some(Step::File(Change {
                    path: CONFIG.into(),
                    before: Some(bytes),
                    after: None,
                }));
                match crate::config::Config::load(&plan.root) {
                    Ok(config) => Some(config),
                    Err(e) => {
                        plan.incomplete.push(format!("{CONFIG} could not be loaded ({e}); documentation annotation scan skipped; remove @code annotations manually"));
                        None
                    }
                }
            }
            Err(e) => {
                plan.preserved.push(format!("{CONFIG} (unreadable: {e})"));
                plan.incomplete.push(format!(
                    "{CONFIG} is unreadable; documentation annotation scan skipped"
                ));
                None
            }
        }
    } else {
        None
    };
    let in_docs = |p: &str| {
        config
            .as_ref()
            .is_some_and(|c| c.include.docs.iter().any(|s| s.may_contain(p)))
    };
    let found = paths::walk(&plan.root, &|p| {
        let overlaps = |s: &str| s == p || under(p, s) || under(s, p);
        dirs.iter().any(|s| overlaps(s))
            || reference_paths().iter().any(|s| overlaps(s))
            || in_docs(p)
    })?;
    for paths::Skipped { path, code, reason } in found.skipped {
        if code == DiagnosticCode::UnsafePath && dirs.iter().any(|s| under(&path, s)) {
            // A link inside the managed Skill directory is rejected the way
            // init rejects it, in the plain and the shared layout alike.
            return Err(format!(
                "{path} is a link inside the managed Skill directory; {LINK_GUIDANCE}"
            ));
        }
        if code == DiagnosticCode::UnsafePath && SKILL_DIRS.iter().any(|s| under(s, &path)) {
            // An ancestor link that resolved inside the project; it is not
            // inspected, followed, or removed.
            plan.skipped.push(format!("{path} ({reason})"));
            continue;
        }
        if SKILL_DIRS.iter().any(|s| *s == path || under(s, &path))
            || dirs.iter().any(|s| *s == path || under(s, &path))
        {
            // Never treat an unsafe skill directory or ancestor as cleanable.
            return Err(format!("unsafe managed path: {path} ({reason})"));
        }
        if dirs.iter().any(|s| under(&path, s)) {
            plan.preserved.push(format!("{path} ({reason})"));
        } else if in_docs(&path) {
            plan.incomplete.push(format!(
                "{path} ({reason}) is in documentation scope; annotations not inspected"
            ));
        } else {
            plan.skipped.push(format!("{path} ({reason})"));
        }
    }
    let mut skill_steps = Vec::new();
    for dir in &dirs {
        let record = owned(&plan.root, dir)?;
        let mut removals = Vec::new();
        let mut modified = false;
        // Owned subdirectories come from the record rather than from the files
        // still present, so a rerun still finds them after their files are gone.
        let mut directories = BTreeSet::new();
        for (file, digest) in record.iter().flatten() {
            let path = format!("{dir}/{file}");
            directories.extend(
                Path::new(&path)
                    .ancestors()
                    .skip(1)
                    .filter_map(Path::to_str)
                    .take_while(|p| under(p, dir))
                    .map(String::from),
            );
            let Some(bytes) = paths::read_optional(&plan.root, &path)? else {
                continue;
            };
            if hash(&bytes) == *digest {
                removals.push(Change {
                    path,
                    before: Some(bytes),
                    after: None,
                });
            } else {
                plan.preserved.push(format!("{path} (modified)"));
                modified = true;
            }
        }
        removals.extend(leftovers(&plan.root, &found.files, dir, record.as_ref())?);
        // Keep the ownership record while modified owned files remain.
        let remove_record = record.is_some() && !modified;
        let marker = format!("{dir}/{RECORD}");
        for file in found.files.iter().filter(|f| under(f, dir)) {
            let planned =
                removals.iter().any(|c| &c.path == file) || (remove_record && *file == marker);
            if !planned && !plan.preserved.iter().any(|p| p.starts_with(file.as_str())) {
                plan.preserved.push(file.clone());
            }
        }
        skill_steps.extend(removals.into_iter().map(Step::File));
        let unpreserved = |d: &str| !plan.preserved.iter().any(|p| under(p, d));
        if remove_record {
            // The record goes only after the files and directories it covers,
            // so a rerun after a partial failure still knows what to remove.
            // Deepest first; only directories with no preserved content.
            let mut directories: Vec<_> =
                directories.into_iter().filter(|d| unpreserved(d)).collect();
            directories.sort_by_key(|d| std::cmp::Reverse(d.matches('/').count()));
            for directory in directories {
                if paths::exists(&plan.root, &directory)? {
                    skill_steps.push(Step::Directory(directory));
                }
            }
            skill_steps.push(Step::File(Change {
                before: Some(paths::read(&plan.root, &marker)?),
                path: marker,
                after: None,
            }));
        }
        // Without a record, as after a failed run removed it, only a directory
        // that holds no user data is removed.
        let removable = if record.is_some() {
            remove_record && unpreserved(dir)
        } else {
            holds_no_user_data(&paths::resolve(&plan.root, dir)?)?
        };
        if removable {
            skill_steps.push(Step::Directory(dir.into()));
        }
    }
    for file in found.files {
        if dirs.iter().any(|s| under(&file, s)) || file == CONFIG {
            continue;
        }
        let selected = file.ends_with(".md")
            && config
                .as_ref()
                .is_some_and(|c| c.include.docs.iter().any(|p| p.covers(&file)));
        let ref_candidate = reference_paths()
            .iter()
            .any(|p| *p == file || under(&file, p));
        if !selected && !ref_candidate {
            continue;
        }
        let bytes = match paths::read(&plan.root, &file) {
            Ok(bytes) => bytes,
            Err(e) if selected => {
                plan.incomplete.push(format!(
                    "{file} (unreadable: {e}); annotations not inspected"
                ));
                continue;
            }
            Err(e) => {
                plan.skipped.push(format!("{file} (unreadable: {e})"));
                continue;
            }
        };
        if ref_candidate
            && bytes
                .to_ascii_lowercase()
                .windows(NAME.len())
                .any(|w| w == NAME)
        {
            plan.references.push(file.clone());
        }
        if !selected {
            continue;
        }
        let text = match std::str::from_utf8(&bytes) {
            Ok(text) if !text.contains('\0') => text,
            _ => {
                plan.incomplete.push(format!(
                    "{file} (non-UTF-8 or binary); annotations not inspected"
                ));
                continue;
            }
        };
        let parsed = crate::markdown::parse(text);
        for example in crate::markdown::html_block_annotations(text) {
            let location = format!("{file}:{}", example.line);
            if example.terminated {
                plan.preserved
                    .push(format!("{location} (inside HTML block example)"));
            } else {
                plan.preserved.push(format!(
                    "{location} (inside an unterminated HTML block, review manually)"
                ));
                plan.incomplete.push(format!(
                    "{location} is inside an unterminated HTML block; annotation-looking line not removed"
                ));
            }
        }
        let mut lines = BTreeSet::new();
        for annotation in parsed
            .sections
            .iter()
            .flat_map(|s| &s.annotations)
            .chain(parsed.diagnostics.iter().map(|d| &d.annotation))
        {
            if relative(&annotation.target).is_ok() {
                lines.insert(annotation.line);
            } else {
                plan.preserved
                    .push(format!("{file}:{} (malformed annotation)", annotation.line));
            }
        }
        let after: String = text
            .split_inclusive('\n')
            .enumerate()
            .filter(|(i, _)| !lines.contains(&(i + 1)))
            .map(|(_, line)| line)
            .collect();
        if after.as_bytes() != bytes {
            plan.steps.push(Step::File(Change {
                path: file,
                before: Some(bytes),
                after: Some(after.into_bytes()),
            }));
        }
    }
    // Rewrites first and the configuration last; each ownership record already
    // follows what it covers. A rerun after a partial failure then still finds
    // the documentation scope and ownership it needs to finish.
    plan.steps.extend(skill_steps);
    plan.steps.extend(config_removal);
    Ok(plan)
}
/// Remove `dir` if it is still a real, empty directory, and describe the result.
#[expect(
    clippy::disallowed_methods,
    reason = "This and `replace` are the only places that change user files."
)]
fn remove_empty_dir(root: &Path, dir: &str) -> Result<String, String> {
    let path = paths::resolve(root, dir)?;
    let error = |e: std::io::Error| format!("{}: {e}", path.display());
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(String::new()),
        Err(e) => return Err(error(e)),
        Ok(_) => {}
    }
    if fs::read_dir(&path).map_err(error)?.next().is_some() {
        return Ok(format!("Kept non-empty directory: {dir}\n"));
    }
    fs::remove_dir(&path).map_err(error)?;
    Ok(format!("Removed empty directory: {dir}\n"))
}
pub fn apply_deinit(plan: &RemovalPlan) -> Outcome {
    let notes = match apply(&plan.root, &plan.steps) {
        Ok(notes) => notes,
        Err(e) => return outcome(Err(e)),
    };
    if plan.incomplete.is_empty() {
        return outcome(Ok(format!("Removal complete.\n{notes}{plan}")));
    }
    Outcome {
        stdout: format!("Applied the confirmed changes.\n{notes}{plan}"),
        stderr: format!(
            "Removal incomplete; manual review required:\n- {}\n",
            plan.incomplete.join("\n- ")
        ),
        code: 1,
    }
}
fn reference_paths() -> &'static [&'static str] {
    &[
        ".github",
        ".gitlab-ci.yml",
        ".circleci",
        ".buildkite",
        "azure-pipelines.yml",
        "Jenkinsfile",
        ".githooks",
        ".husky",
        "hooks",
        "scripts",
        "tool",
        "tools",
        "bin",
        "justfile",
        "Justfile",
        "Makefile",
        "package.json",
        "Taskfile.yml",
        ".vscode/tasks.json",
        "lefthook.yml",
        "lefthook.yaml",
        ".pre-commit-config.yaml",
        "flake.nix",
        "AGENTS.md",
        "CLAUDE.md",
        ".claude/settings.json",
    ]
}
static SERIAL: AtomicU64 = AtomicU64::new(0);
fn unique() -> String {
    format!(
        "{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        SERIAL.fetch_add(1, Ordering::Relaxed)
    )
}
/// A fresh file in `dir` whose name [`is_temp`] recognizes.
fn temp_file(dir: &Path) -> PathBuf {
    dir.join(format!("{TEMP_PREFIX}{}", unique()))
}
/// Write or remove one target atomically. New content goes to a temporary
/// file in the target's directory and is renamed over the target, so the
/// target holds either its old or its new content. A rewrite keeps the
/// target's permissions; a new file gets the platform defaults.
#[expect(
    clippy::disallowed_methods,
    reason = "This and `remove_empty_dir` are the only places that change user files."
)]
fn replace(root: &Path, name: &str, bytes: Option<&[u8]>) -> Result<(), String> {
    let path = paths::resolve(root, name)?;
    let error = |e: std::io::Error| format!("{}: {e}", path.display());
    let Some(bytes) = bytes else {
        return fs::remove_file(&path).map_err(error);
    };
    let parent = path.parent().ok_or("missing parent")?;
    fs::create_dir_all(parent).map_err(error)?;
    paths::resolve(root, name)?;
    let permissions = fs::symlink_metadata(&path)
        .ok()
        .filter(|m| m.is_file())
        .map(|m| m.permissions());
    let temp = temp_file(parent);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        if permissions.is_some() {
            // Private until the target's permissions are applied.
            options.mode(0o600);
        }
    }
    let result = options
        .open(&temp)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            if let Some(permissions) = permissions {
                file.set_permissions(permissions)?;
            }
            file.sync_all()
        })
        .and_then(|_| fs::rename(&temp, &path));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result.map_err(error)
}
/// Apply `steps` in order, one atomic step per file, and return notes on the
/// directories. Nothing is written if any file differs from the plan or any
/// path became unsafe. A failure stops at that step and names the paths that
/// changed and those that did not; because plans are computed from the files
/// on disk, rerunning the command finishes the rest.
fn apply(root: &Path, steps: &[Step]) -> Result<String, String> {
    for step in steps {
        match step {
            Step::File(change) if paths::read_optional(root, &change.path)? != change.before => {
                return Err(format!(
                    "plan is stale; no changes applied: {}",
                    change.path
                ));
            }
            Step::File(_) => {}
            Step::Directory(dir) => {
                paths::resolve(root, dir)?;
            }
        }
    }
    let mut notes = String::new();
    for (index, step) in steps.iter().enumerate() {
        let result = match step {
            Step::File(change) => replace(root, &change.path, change.after.as_deref()),
            Step::Directory(dir) => remove_empty_dir(root, dir).map(|note| notes.push_str(&note)),
        };
        if let Err(e) = result {
            let list = |steps: &[Step]| {
                if steps.is_empty() {
                    return "none".to_string();
                }
                let paths: Vec<_> = steps.iter().map(Step::path).collect();
                paths.join(", ")
            };
            return Err(format!(
                "Failed to change {}: {e}\nChanged: {}\nNot changed: {}\nRun the same command again to finish; completed changes are not repeated.\n",
                step.path(),
                list(&steps[..index]),
                list(&steps[index..])
            ));
        }
    }
    Ok(notes)
}

#[cfg(test)]
#[expect(clippy::disallowed_methods, reason = "A test prepares its files.")]
mod tests {
    use super::*;
    #[test]
    fn uninstall_guidance_names_only_supported_channels() {
        let guidance = uninstall_guidance();
        for expected in ["delete", "nix profile remove", "cargo uninstall kokoronome"] {
            assert!(guidance.contains(expected), "{expected}: {guidance}");
        }
        for removed in ["brew", "Homebrew", "npm"] {
            assert!(!guidance.contains(removed), "{removed}: {guidance}");
        }
    }
    #[test]
    fn invalid_parent_fails_preflight_without_changes() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        fs::write(root.join("first"), b"original").unwrap();
        // A file used as a parent directory is rejected during preflight.
        fs::write(root.join("blocker"), b"block").unwrap();
        let steps = vec![
            Step::File(Change {
                path: "first".into(),
                before: Some(b"original".to_vec()),
                after: Some(b"changed".to_vec()),
            }),
            Step::File(Change {
                path: "blocker/child".into(),
                before: None,
                after: Some(b"new".to_vec()),
            }),
        ];
        let error = apply(root, &steps).unwrap_err();
        assert!(error.contains("not a directory"), "{error}");
        assert_eq!(fs::read(root.join("first")).unwrap(), b"original");
    }
    /// Every path under `root`: a file with its content, a directory with `None`.
    fn tree(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
        let mut found = BTreeMap::new();
        let mut pending = vec![root.to_path_buf()];
        while let Some(dir) = pending.pop() {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                let name = path.strip_prefix(root).unwrap().to_path_buf();
                if path.is_dir() {
                    found.insert(name, None);
                    pending.push(path);
                } else {
                    found.insert(name, Some(fs::read(path).unwrap()));
                }
            }
        }
        found
    }
    /// A project with annotated documentation, code, and empty Skill parents.
    fn project() -> (tempfile::TempDir, PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(temp.path()).unwrap();
        for dir in ["docs", "src", ".agents/skills", ".claude/skills"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        fs::write(root.join("src/a.rs"), "fn a() {}\n").unwrap();
        for doc in ["docs/one.md", "docs/two.md"] {
            fs::write(root.join(doc), "<!-- @code src/a.rs -->\n# A\n").unwrap();
        }
        (temp, root)
    }
    fn install(root: &Path, options: &InitOptions) {
        let result = init(root, options, &mut |_| false);
        assert_eq!(result.code, 0, "{}", result.stderr);
    }
    fn uninstall(root: &Path) {
        let result = apply_deinit(&plan_deinit(root).unwrap());
        assert_eq!(result.code, 0, "{}", result.stderr);
    }
    /// Leave `root` as a process killed after `done` steps would. With
    /// `writing`, it was also writing the next file of a Skill directory; this
    /// imitates the temporary file that [`replace`] leaves then.
    fn interrupt(root: &Path, steps: &[Step], done: usize, writing: bool) {
        apply(root, &steps[..done]).unwrap();
        if let Some(Step::File(Change {
            path,
            after: Some(bytes),
            ..
        })) = steps.get(done).filter(|_| writing)
        {
            let parent = root.join(path).parent().unwrap().to_path_buf();
            if SKILL_DIRS.iter().any(|dir| parent == root.join(dir)) {
                fs::create_dir_all(&parent).unwrap();
                fs::write(temp_file(&parent), &bytes[..bytes.len() / 2]).unwrap();
            }
        }
    }
    const ALL: InitOptions = InitOptions {
        dry_run: false,
        yes: true,
        force: true,
        claude: true,
    };
    /// Replace the installed Skill with one from an older version.
    fn downgrade(root: &Path) {
        for dir in SKILL_DIRS {
            let old = b"old skill";
            fs::write(root.join(dir).join("SKILL.md"), old).unwrap();
            let record = serde_json::json!({"SKILL.md": hash(old)});
            fs::write(root.join(dir).join(RECORD), record.to_string()).unwrap();
        }
    }
    #[test]
    fn init_interrupted_after_any_step_can_be_finished() {
        for upgrade in [false, true] {
            let prepare = || {
                let (temp, root) = project();
                if upgrade {
                    install(&root, &ALL);
                    downgrade(&root);
                }
                (temp, root)
            };
            let (_temp, finished) = prepare();
            let count = plan_init(&finished, &ALL).unwrap().1.len();
            assert_eq!(count, if upgrade { 4 } else { 5 });
            install(&finished, &ALL);
            let installed = tree(&finished);
            for done in 0..=count {
                for writing in [false, true] {
                    let case = format!("upgrade {upgrade}, {done} steps, writing {writing}");
                    let (_temp, root) = prepare();
                    interrupt(&root, &plan_init(&root, &ALL).unwrap().1, done, writing);
                    install(&root, &ALL);
                    assert_eq!(tree(&root), installed, "init again: {case}");
                }
            }
        }
    }
    /// An interrupted upgrade is different: the record may already hold the new
    /// hash, and `deinit` then keeps the old Skill file as an edited one.
    #[test]
    fn fresh_init_interrupted_after_any_step_can_be_removed() {
        let (_temp, finished) = project();
        let count = plan_init(&finished, &ALL).unwrap().1.len();
        install(&finished, &ALL);
        uninstall(&finished);
        let mut removed = tree(&finished);
        // Later steps first: only a run that wrote no configuration leaves the
        // documentation as it was, because deinit then does not know its scope.
        for done in (0..=count).rev() {
            for writing in [false, true] {
                let (_temp, root) = project();
                if done == 0 {
                    for doc in ["docs/one.md", "docs/two.md"] {
                        removed.insert(doc.into(), Some(fs::read(root.join(doc)).unwrap()));
                    }
                }
                interrupt(&root, &plan_init(&root, &ALL).unwrap().1, done, writing);
                uninstall(&root);
                assert_eq!(tree(&root), removed, "{done} steps, writing {writing}");
            }
        }
    }
    #[test]
    fn deinit_interrupted_after_any_step_can_be_finished() {
        let prepare = || {
            let (temp, root) = project();
            install(&root, &ALL);
            // An edited Skill file and a user's own file stay.
            let dir = root.join(SKILL_DIRS[1]);
            fs::write(dir.join("SKILL.md"), "my edits").unwrap();
            fs::write(dir.join("extra.txt"), "mine").unwrap();
            (temp, root)
        };
        let (_temp, finished) = prepare();
        let count = plan_deinit(&finished).unwrap().steps.len();
        assert!(count >= 6, "{count}");
        uninstall(&finished);
        let removed = tree(&finished);
        for done in 0..=count {
            let (_temp, root) = prepare();
            interrupt(&root, &plan_deinit(&root).unwrap().steps, done, false);
            uninstall(&root);
            assert_eq!(tree(&root), removed, "{done} steps");
        }
    }
    #[test]
    fn only_exact_temporary_file_names_are_recognized() {
        let fresh = temp_file(Path::new("dir"));
        assert!(is_temp(fresh.file_name().unwrap().to_str().unwrap()));
        for name in [
            ".kokoronome-tmp-",
            ".kokoronome-tmp-1-2",
            ".kokoronome-tmp-1-2-3-4",
            ".kokoronome-tmp-1--3",
            ".kokoronome-tmp-a-2-3",
            ".kokoronome-tmp-1-2-3.md",
            "kokoronome-tmp-1-2-3",
        ] {
            assert!(!is_temp(name), "{name}");
        }
    }
}
