use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReviewSource {
    Staged,
    Base(String),
}

#[derive(Clone, Default)]
pub(crate) struct Snapshot {
    pub(crate) files: BTreeMap<String, String>,
    pub(crate) symlinks: BTreeSet<String>,
    pub(crate) invalid: BTreeSet<Vec<u8>>,
}

fn git(root: &Path, args: &[&str]) -> Result<Output, String> {
    let mut command = Command::new("git");
    command.current_dir(root).args(args);
    command.env("GIT_NO_REPLACE_OBJECTS", "1");
    command
        .output()
        .map_err(|error| format!("cannot run git: {error}"))
}

fn checked(root: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let output = git(root, args)?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(format!(
            "git {} failed: {}",
            args[0],
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

fn oid(value: &str) -> bool {
    (value.len() == 40 || value.len() == 64) && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn text_line(bytes: &[u8]) -> Result<&str, String> {
    std::str::from_utf8(bytes)
        .map(str::trim)
        .map_err(|_| "git returned non-UTF-8 output".into())
}

fn insert(snapshot: &mut Snapshot, mode: &str, id: &str, path: &[u8]) -> Result<(), String> {
    if !oid(id) {
        return Err("invalid Git object id".into());
    }
    let Ok(path) = std::str::from_utf8(path) else {
        snapshot.invalid.insert(path.to_vec());
        return Ok(());
    };
    let inserted = match mode {
        "100644" | "100755" => snapshot
            .files
            .insert(path.to_owned(), id.to_owned())
            .is_none(),
        "120000" => snapshot.symlinks.insert(path.to_owned()),
        "160000" => return Ok(()),
        _ => return Err(format!("unsupported Git file mode: {mode}")),
    };
    if path.is_empty() || !inserted {
        return Err("invalid or duplicate Git path".into());
    }
    Ok(())
}

fn records(data: &[u8]) -> Result<impl Iterator<Item = &[u8]>, String> {
    if !data.is_empty() && !data.ends_with(b"\0") {
        return Err("truncated Git output".into());
    }
    Ok(data
        .split(|byte| *byte == 0)
        .filter(|entry| !entry.is_empty()))
}

fn staged(before: &Snapshot, data: &[u8]) -> Result<Snapshot, String> {
    let mut snapshot = before.clone();
    let mut entries = records(data)?;
    while let Some(header) = entries.next() {
        let fields = text_line(header)?.split(' ').collect::<Vec<_>>();
        let [_, mode, _, id, status] = fields.as_slice() else {
            return Err("invalid Git diff record".into());
        };
        let path = entries.next().ok_or("missing Git diff path")?;
        if let Ok(name) = std::str::from_utf8(path) {
            snapshot.files.remove(name);
            snapshot.symlinks.remove(name);
        } else {
            snapshot.invalid.remove(path);
        }
        match *status {
            "A" | "M" | "T" => insert(&mut snapshot, mode, id, path)?,
            "D" => (),
            "U" => return Err("unmerged index entries".into()),
            _ => return Err(format!("unexpected Git diff status: {status}")),
        }
    }
    Ok(snapshot)
}

fn tree(root: &Path, commit: &str) -> Result<Snapshot, String> {
    let output = checked(root, &["ls-tree", "-r", "-z", commit])?;
    let mut snapshot = Snapshot::default();
    for entry in records(&output)? {
        let tab = entry
            .iter()
            .position(|byte| *byte == b'\t')
            .ok_or("invalid tree record")?;
        let header = std::str::from_utf8(&entry[..tab]).map_err(|_| "invalid tree record")?;
        let mut fields = header.split(' ');
        let (Some(mode), Some(kind), Some(id), None) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            return Err("invalid tree record".into());
        };
        if kind != "blob" && kind != "commit" {
            return Err("invalid tree object type".into());
        }
        insert(&mut snapshot, mode, id, &entry[tab + 1..])?;
    }
    Ok(snapshot)
}

fn resolve(root: &Path, revision: &str) -> Result<String, String> {
    let expression = format!("{revision}^{{commit}}");
    let output = checked(
        root,
        &["rev-parse", "--verify", "--end-of-options", &expression],
    )?;
    let id = text_line(&output)?;
    if !oid(id) {
        return Err("invalid resolved commit".into());
    }
    Ok(id.to_owned())
}

pub(crate) fn snapshots(
    root: &Path,
    source: &ReviewSource,
) -> Result<(Snapshot, Snapshot), String> {
    match source {
        ReviewSource::Staged => {
            let mut args = vec![
                "diff",
                "--cached",
                "--raw",
                "-z",
                "--relative",
                "--no-renames",
                "--no-abbrev",
                "--ita-invisible-in-index",
                "--no-ext-diff",
                "--no-textconv",
            ];
            let head = resolve(root, "HEAD");
            let before = match &head {
                Ok(id) => {
                    args.push(id);
                    tree(root, id)?
                }
                Err(error) => {
                    let reference = git(root, &["symbolic-ref", "--quiet", "HEAD"])?;
                    if !reference.status.success() {
                        return Err(error.clone());
                    }
                    let name = text_line(&reference.stdout)?;
                    let exists = git(root, &["show-ref", "--verify", "--quiet", name])?;
                    if exists.status.code() != Some(1) {
                        return Err(error.clone());
                    }
                    Snapshot::default()
                }
            };
            args.extend(["--", "."]);
            let after = staged(&before, &checked(root, &args)?)?;
            Ok((before, after))
        }
        ReviewSource::Base(base) => {
            let base = resolve(root, base)?;
            let head = resolve(root, "HEAD")?;
            let output = checked(root, &["merge-base", &base, &head])?;
            let ancestor = text_line(&output)?;
            if !oid(ancestor) {
                return Err("invalid merge base".into());
            }
            Ok((tree(root, ancestor)?, tree(root, &head)?))
        }
    }
}

pub(crate) fn blobs(
    root: &Path,
    ids: &BTreeSet<String>,
) -> Result<BTreeMap<String, Vec<u8>>, String> {
    if ids.iter().any(|id| !oid(id)) {
        return Err("invalid Git object id".into());
    }
    if ids.is_empty() {
        return Ok(BTreeMap::new());
    }
    let mut child = Command::new("git")
        .current_dir(root)
        .args(["cat-file", "--batch"])
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("cannot run git: {error}"))?;
    let mut stdin = child.stdin.take().ok_or("cannot open git stdin")?;
    let output = std::thread::scope(|scope| {
        let writer = scope.spawn(move || -> std::io::Result<()> {
            for id in ids {
                writeln!(stdin, "{id}")?;
            }
            Ok(())
        });
        let output = child.wait_with_output();
        let written = writer
            .join()
            .map_err(|_| "Git input writer failed".to_owned())?;
        written.map_err(|error| format!("cannot write Git input: {error}"))?;
        output.map_err(|error| format!("cannot read Git output: {error}"))
    })?;
    if !output.status.success() {
        return Err(format!(
            "git cat-file failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    parse_blobs(ids, &output.stdout)
}

fn parse_blobs(
    ids: &BTreeSet<String>,
    mut data: &[u8],
) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut result = BTreeMap::new();
    for id in ids {
        let end = data
            .iter()
            .position(|byte| *byte == b'\n')
            .ok_or("invalid Git blob header")?;
        let header = std::str::from_utf8(&data[..end]).map_err(|_| "invalid Git blob header")?;
        let mut fields = header.split(' ');
        let (Some(actual), Some("blob"), Some(size), None) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            return Err("invalid Git blob header".into());
        };
        if !actual.eq_ignore_ascii_case(id) {
            return Err("unexpected Git blob id".into());
        }
        let size: usize = size.parse().map_err(|_| "invalid Git blob size")?;
        data = &data[end + 1..];
        if size >= data.len() || data[size] != b'\n' {
            return Err("truncated Git blob".into());
        }
        result.insert(id.clone(), data[..size].to_vec());
        data = &data[size + 1..];
    }
    if !data.is_empty() {
        return Err("unexpected Git blob output".into());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_batch_responses() {
        let ids = BTreeSet::from(["a".repeat(40)]);
        assert!(parse_blobs(&ids, b"bad\n").is_err());
        assert!(parse_blobs(&ids, format!("{} blob 3\nab", "a".repeat(40)).as_bytes()).is_err());
    }

    #[test]
    fn reads_initial_staged_raw_blob() {
        let dir = tempfile::tempdir().unwrap();
        assert!(Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir.path())
            .status()
            .unwrap()
            .success());
        std::fs::write(dir.path().join("file"), b"raw\n").unwrap();
        assert!(Command::new("git")
            .args(["add", "file"])
            .current_dir(dir.path())
            .status()
            .unwrap()
            .success());
        let (before, after) = snapshots(dir.path(), &ReviewSource::Staged).unwrap();
        assert!(before.files.is_empty());
        let ids = after.files.values().cloned().collect();
        assert_eq!(
            blobs(dir.path(), &ids).unwrap().values().next().unwrap(),
            b"raw\n"
        );
    }

    #[test]
    fn rejects_invalid_index_records() {
        let before = Snapshot::default();
        assert!(staged(&before, b"bad\0").is_err());
        assert!(staged(&before, b":100644 000000 abc def U\0file\0").is_err());
    }
}
