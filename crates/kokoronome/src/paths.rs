//! Path safety shared by project discovery and lifecycle changes: symlinks and
//! reparse points are never followed, and every existing component must match
//! its directory entry exactly.
use crate::output::DiagnosticCode;
use std::{
    fs,
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
};

pub(crate) fn is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    metadata.file_type().is_symlink()
}

/// Whether `path` lies below `dir`.
pub(crate) fn under(path: &str, dir: &str) -> bool {
    path.strip_prefix(dir)
        .is_some_and(|rest| rest.starts_with('/'))
}

/// Resolve `relative` under the canonical `root`. Existing components must not
/// be links and must be spelled exactly as their directory entries, even on
/// case-folding file systems; trailing components may be missing.
pub(crate) fn resolve(root: &Path, relative: &str) -> Result<PathBuf, String> {
    crate::config::validate_path(relative)?;
    let root_metadata =
        fs::symlink_metadata(root).map_err(|e| format!("{}: {e}", root.display()))?;
    if is_link(&root_metadata) || !root_metadata.is_dir() {
        return Err(format!("unsafe project root: {}", root.display()));
    }
    let mut path = root.to_path_buf();
    let mut parent_is_dir = true;
    let segments: Vec<&str> = relative.split('/').collect();
    for (index, segment) in segments.iter().enumerate() {
        if !parent_is_dir {
            return Err(format!("not a directory: {relative}"));
        }
        let exact = fs::read_dir(&path)
            .and_then(|entries| entries.collect::<Result<Vec<_>, _>>())
            .map_err(|e| format!("{relative}: {e}"))?
            .iter()
            .any(|entry| entry.file_name() == *segment);
        path.push(segment);
        match fs::symlink_metadata(&path) {
            Ok(_) if !exact => {
                return Err(format!(
                    "path spelling does not match directory entry: {relative}"
                ))
            }
            Ok(metadata) if is_link(&metadata) => {
                return Err(format!(
                    "symlink/reparse point is not managed: {}",
                    segments[..=index].join("/")
                ))
            }
            Ok(metadata) => parent_is_dir = metadata.is_dir(),
            Err(e) if e.kind() == ErrorKind::NotFound => {
                // The remaining components cannot exist either.
                path.extend(relative.split('/').skip(index + 1));
                return Ok(path);
            }
            Err(e) => return Err(format!("{relative}: {e}")),
        }
    }
    Ok(path)
}

/// Read the regular file at `relative` under `root`; see [`resolve`].
pub(crate) fn read(root: &Path, relative: &str) -> Result<Vec<u8>, String> {
    let path = resolve(root, relative)?;
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.is_file() => {
            // One byte more than the file holds, so that a read finds the end
            // without growing the buffer. The caller may keep the content.
            let size = usize::try_from(metadata.len()).unwrap_or(0);
            let mut buffer = vec![0; size.saturating_add(1)];
            let length = read_file(&path, &mut buffer).map_err(|e| format!("{relative}: {e}"))?;
            buffer.truncate(length);
            Ok(buffer)
        }
        Ok(_) => Err(format!("not a regular file: {relative}")),
        Err(e) => Err(format!("{relative}: {e}")),
    }
}

/// Fill `buffer` from its start with the file at `path`, and return the length
/// of the content. The buffer only grows, so that a scan can reuse it.
#[expect(
    clippy::disallowed_methods,
    reason = "This is the one place that reads a managed file."
)]
fn read_file(path: &Path, buffer: &mut Vec<u8>) -> std::io::Result<usize> {
    let mut file = fs::File::open(path)?;
    let mut length = 0;
    loop {
        if length == buffer.len() {
            buffer.resize((length * 2).max(32 * 1024), 0);
        }
        match file.read(&mut buffer[length..]) {
            Ok(0) => return Ok(length),
            Ok(count) => length += count,
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

/// Whether anything exists at `relative` under `root`, without following a
/// link. A link or mismatched spelling on the way is an error; see [`resolve`].
pub(crate) fn exists(root: &Path, relative: &str) -> Result<bool, String> {
    let path = resolve(root, relative)?;
    match fs::symlink_metadata(&path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("{relative}: {e}")),
    }
}

/// [`read`], or `None` if nothing exists at `relative`.
pub(crate) fn read_optional(root: &Path, relative: &str) -> Result<Option<Vec<u8>>, String> {
    if exists(root, relative)? {
        read(root, relative).map(Some)
    } else {
        Ok(None)
    }
}

/// An entry the walk did not inspect, with its diagnostic code.
pub(crate) struct Skipped {
    pub path: String,
    pub code: DiagnosticCode,
    pub reason: String,
}

/// Non-directory entries found by a walk, plus entries that were not
/// inspected. [`read`] rejects entries that are not regular files.
pub(crate) struct Walk {
    pub files: Vec<String>,
    pub skipped: Vec<Skipped>,
}

/// A non-directory entry that a scan just checked: no link leads to it, and its
/// path is spelled as on disk.
pub(crate) struct Found<'a> {
    pub relative: &'a str,
    path: &'a Path,
    is_file: bool,
}

impl Found<'_> {
    /// Read the entry through `buffer`, with the same result as [`read`].
    pub(crate) fn read<'b>(&self, buffer: &'b mut Vec<u8>) -> Result<&'b [u8], String> {
        let relative = self.relative;
        crate::config::validate_path(relative)?;
        if !self.is_file {
            return Err(format!("not a regular file: {relative}"));
        }
        let length = read_file(self.path, buffer).map_err(|e| format!("{relative}: {e}"))?;
        Ok(&buffer[..length])
    }
}

/// Walk `root` in name order without following links, skipping Git metadata
/// and entries for which `relevant` is false. Only an unreadable root is an
/// error; other problems are recorded in `skipped`.
pub(crate) fn walk(root: &Path, relevant: &dyn Fn(&str) -> bool) -> Result<Walk, String> {
    let mut files = Vec::new();
    let skipped = scan(root, relevant, &mut |found| {
        files.push(found.relative.to_owned());
    })?;
    Ok(Walk { files, skipped })
}

/// [`walk`], but pass each file to `on_file` as soon as it is found. Reading it
/// there needs no second check of the path.
pub(crate) fn scan(
    root: &Path,
    relevant: &dyn Fn(&str) -> bool,
    on_file: &mut dyn FnMut(Found),
) -> Result<Vec<Skipped>, String> {
    let mut skipped = Vec::new();
    visit(root, "", &mut skipped, relevant, on_file)?;
    Ok(skipped)
}

fn visit(
    root: &Path,
    directory: &str,
    skipped: &mut Vec<Skipped>,
    relevant: &dyn Fn(&str) -> bool,
    on_file: &mut dyn FnMut(Found),
) -> Result<(), String> {
    let path = if directory.is_empty() {
        root.to_path_buf()
    } else {
        root.join(directory)
    };
    let entries = match fs::symlink_metadata(&path) {
        Ok(m) if !is_link(&m) && m.is_dir() => fs::read_dir(&path)
            .and_then(|entries| entries.collect::<Result<Vec<_>, _>>())
            .map_err(|e| format!("unreadable: {e}")),
        Ok(_) => Err("changed during discovery; not inspected".into()),
        Err(e) => Err(format!("unreadable: {e}")),
    };
    let mut entries = match entries {
        Ok(entries) => entries,
        Err(e) if directory.is_empty() => return Err(format!("{}: {e}", path.display())),
        Err(reason) => {
            skipped.push(Skipped {
                path: directory.into(),
                code: DiagnosticCode::ReadDirectory,
                reason,
            });
            return Ok(());
        }
    };
    entries.sort_by_cached_key(|e| e.file_name());
    for entry in entries {
        let raw = entry.file_name();
        if raw == ".git" {
            continue;
        }
        let name = raw.to_string_lossy();
        let rel = if directory.is_empty() {
            name.into_owned()
        } else {
            format!("{directory}/{name}")
        };
        if !relevant(&rel) {
            continue;
        }
        let (code, reason) = if raw.to_str().is_none() {
            (
                DiagnosticCode::InvalidPath,
                "non-UTF-8 name; not inspected".into(),
            )
        } else {
            let path = entry.path();
            match fs::symlink_metadata(&path) {
                Err(e) => (DiagnosticCode::ReadMetadata, format!("unreadable: {e}")),
                Ok(m) if is_link(&m) => (
                    DiagnosticCode::UnsafePath,
                    "symlink/reparse point; not followed".into(),
                ),
                Ok(m) if m.is_dir() => {
                    visit(root, &rel, skipped, relevant, on_file)?;
                    continue;
                }
                Ok(m) => {
                    on_file(Found {
                        relative: &rel,
                        path: &path,
                        is_file: m.is_file(),
                    });
                    continue;
                }
            }
        };
        skipped.push(Skipped {
            path: rel,
            code,
            reason,
        });
    }
    Ok(())
}

// Callers pass a canonical root and stop at the first problem, so only direct
// calls show that each check here holds without the others.
#[cfg(all(test, unix))]
#[expect(clippy::disallowed_methods, reason = "A test prepares its files.")]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};
    /// A project with `dir/file`, and beside it links to the project and the file.
    fn project() -> (tempfile::TempDir, PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(temp.path()).unwrap().join("project");
        fs::create_dir_all(root.join("dir")).unwrap();
        fs::write(root.join("dir/file"), "content").unwrap();
        symlink(&root, temp.path().join("link")).unwrap();
        symlink("file", root.join("dir/link")).unwrap();
        (temp, root)
    }
    /// Run `check` while `path` has `mode`.
    fn with_mode<T>(path: &Path, mode: u32, check: impl FnOnce() -> T) -> T {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
        let result = check();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        result
    }
    #[test]
    fn a_root_that_is_a_link_or_a_file_is_rejected() {
        let (temp, root) = project();
        for unsafe_root in [temp.path().join("link"), root.join("dir/file")] {
            let error = resolve(&unsafe_root, "dir").unwrap_err();
            assert!(error.contains("unsafe project root"), "{error}");
            let error = walk(&unsafe_root, &|_| true).err().unwrap();
            assert!(error.contains("not inspected"), "{error}");
        }
    }
    #[test]
    fn a_link_as_the_last_component_is_rejected() {
        let (_temp, root) = project();
        for error in [
            resolve(&root, "dir/link").unwrap_err(),
            read(&root, "dir/link").unwrap_err(),
            exists(&root, "dir/link").unwrap_err(),
        ] {
            assert!(error.contains("symlink/reparse point"), "{error}");
        }
    }
    #[test]
    fn only_a_regular_file_is_read() {
        let (_temp, root) = project();
        assert_eq!(read(&root, "dir/file").unwrap(), b"content");
        let error = read(&root, "dir").unwrap_err();
        assert_eq!(error, "not a regular file: dir");
    }
    #[test]
    fn an_entry_that_cannot_be_inspected_is_not_reported_as_missing() {
        let (_temp, root) = project();
        assert!(!exists(&root, "dir/missing").unwrap());
        // Names in the directory can be listed, but not inspected.
        let (resolved, found) = with_mode(&root.join("dir"), 0o400, || {
            (resolve(&root, "dir/file"), exists(&root, "dir/file"))
        });
        assert!(resolved.is_err());
        assert!(found.is_err());
    }
    #[test]
    fn an_unreadable_directory_is_skipped_and_an_unreadable_root_is_an_error() {
        let (_temp, root) = project();
        let found = with_mode(&root.join("dir"), 0, || walk(&root, &|_| true)).unwrap();
        assert!(found.files.is_empty());
        assert_eq!(found.skipped.len(), 1);
        assert_eq!(found.skipped[0].path, "dir");
        assert_eq!(found.skipped[0].code, DiagnosticCode::ReadDirectory);
        assert!(with_mode(&root, 0, || walk(&root, &|_| true)).is_err());
    }
}
