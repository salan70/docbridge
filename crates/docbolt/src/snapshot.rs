use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Output, Stdio};
use std::thread::JoinHandle;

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

#[expect(
    clippy::disallowed_methods,
    reason = "This is the one place that runs a program."
)]
fn git_command(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new("git");
    command.current_dir(root).args(args);
    command.env("GIT_NO_REPLACE_OBJECTS", "1");
    command
}

/// A running Git command, so that commands that do not need each other's output
/// can overlap.
struct Running {
    name: String,
    child: Child,
}

fn start(root: &Path, args: &[&str]) -> Result<Running, String> {
    let child = git_command(root, args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("cannot run git: {error}"))?;
    let name = args[0].to_owned();
    Ok(Running { name, child })
}

impl Running {
    fn output(self) -> Result<Output, String> {
        self.child
            .wait_with_output()
            .map_err(|error| format!("cannot run git: {error}"))
    }

    fn checked(self) -> Result<Vec<u8>, String> {
        let name = self.name.clone();
        let output = self.output()?;
        if output.status.success() {
            Ok(output.stdout)
        } else {
            Err(failure(&name, &output.stderr))
        }
    }
}

fn failure(name: &str, stderr: &[u8]) -> String {
    let stderr = String::from_utf8_lossy(stderr);
    format!("git {name} failed: {}", stderr.trim())
}

fn git(root: &Path, args: &[&str]) -> Result<Output, String> {
    start(root, args)?.output()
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

fn list_tree(root: &Path, commit: &str) -> Result<Running, String> {
    start(root, &["ls-tree", "-r", "-z", commit])
}

fn tree(listing: Running) -> Result<Snapshot, String> {
    let output = listing.checked()?;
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

fn start_resolve(root: &Path, revision: &str) -> Result<Running, String> {
    let expression = format!("{revision}^{{commit}}");
    let args = ["rev-parse", "--verify", "--end-of-options", &expression];
    start(root, &args)
}

fn resolved(revision: Running) -> Result<String, String> {
    let output = revision.checked()?;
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
            let head = resolved(start_resolve(root, "HEAD")?);
            let before = match &head {
                Ok(id) => {
                    args.push(id);
                    Some(list_tree(root, id)?)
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
                    None
                }
            };
            args.extend(["--", "."]);
            let changes = start(root, &args)?;
            let before = before.map_or_else(|| Ok(Snapshot::default()), tree)?;
            let after = staged(&before, &changes.checked()?)?;
            Ok((before, after))
        }
        ReviewSource::Base(base) => {
            let (base, head) = (start_resolve(root, base)?, start_resolve(root, "HEAD")?);
            let (base, head) = (resolved(base)?, resolved(head)?);
            let after = list_tree(root, &head)?;
            let output = start(root, &["merge-base", &base, &head])?.checked()?;
            let ancestor = text_line(&output)?;
            if !oid(ancestor) {
                return Err("invalid merge base".into());
            }
            let before = list_tree(root, ancestor)?;
            let after = tree(after)?;
            Ok((tree(before)?, after))
        }
    }
}

/// One `git cat-file` process that serves every blob of a review.
pub(crate) struct Blobs {
    child: Child,
    /// Both ends are gone once Git has stopped.
    pipes: Option<(ChildStdin, BufReader<ChildStdout>)>,
    /// Drains stderr all along, so that Git never blocks on a full pipe.
    stderr: Option<JoinHandle<Vec<u8>>>,
}

impl Blobs {
    /// How many blobs to request before reading them. This many IDs fit in the
    /// smallest pipe buffer, so neither side can block the other.
    pub(crate) const BATCH: usize = 32;

    pub(crate) fn open(root: &Path) -> Result<Self, String> {
        let mut child = git_command(root, &["cat-file", "--batch"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("cannot run git: {error}"))?;
        let requests = child.stdin.take().ok_or("cannot open git stdin")?;
        let responses = child.stdout.take().ok_or("cannot open git stdout")?;
        let mut stderr = child.stderr.take().ok_or("cannot open git stderr")?;
        let stderr = std::thread::spawn(move || {
            let mut printed = Vec::new();
            // What arrived before an error is still worth showing.
            let _ = stderr.read_to_end(&mut printed);
            printed
        });
        Ok(Self {
            child,
            pipes: Some((requests, BufReader::new(responses))),
            stderr: Some(stderr),
        })
    }

    /// Request up to [`Self::BATCH`] blobs. Read each with [`Self::read`], in the
    /// same order.
    pub(crate) fn request(&mut self, ids: &[&str]) -> Result<(), String> {
        let mut lines = ids.join("\n");
        lines.push('\n');
        let (requests, _) = self.pipes.as_mut().ok_or(STOPPED)?;
        let written = requests.write_all(lines.as_bytes());
        written.map_err(|error| self.explain(format!("cannot write Git input: {error}")))
    }

    /// Replace the content of `buffer` with the next requested blob, `id`.
    pub(crate) fn read(&mut self, id: &str, buffer: &mut Vec<u8>) -> Result<(), String> {
        let (_, responses) = self.pipes.as_mut().ok_or(STOPPED)?;
        let read = read_blob(responses, id, buffer);
        read.map_err(|error| self.explain(error))
    }

    /// Wait for Git to exit, and report a failure that no blob showed.
    pub(crate) fn close(mut self) -> Result<(), String> {
        let (success, stderr) = self.stop()?;
        if success {
            Ok(())
        } else {
            Err(failure("cat-file", &stderr))
        }
    }

    /// What Git printed about a failure, or else `error`.
    fn explain(&mut self, error: String) -> String {
        match self.stop() {
            Ok((false, stderr)) if !stderr.is_empty() => failure("cat-file", &stderr),
            Ok(_) | Err(_) => error,
        }
    }

    /// Let Git finish, and return whether it succeeded and what it printed. The
    /// rest of its output is read first, because a closed pipe would fail it.
    fn stop(&mut self) -> Result<(bool, Vec<u8>), String> {
        if let Some((requests, mut responses)) = self.pipes.take() {
            drop(requests);
            let _ = std::io::copy(&mut responses, &mut std::io::sink());
        }
        let status = self.child.wait();
        let status = status.map_err(|error| format!("cannot run git: {error}"))?;
        let stderr = self.stderr.take().ok_or(STOPPED)?;
        let stderr = stderr.join().map_err(|_| "Git error reader failed")?;
        Ok((status.success(), stderr))
    }
}

const STOPPED: &str = "git cat-file has stopped";

fn read_blob(responses: &mut impl BufRead, id: &str, buffer: &mut Vec<u8>) -> Result<(), String> {
    let unreadable = |error| format!("cannot read Git output: {error}");
    buffer.clear();
    responses.read_until(b'\n', buffer).map_err(unreadable)?;
    let header = buffer
        .strip_suffix(b"\n")
        .and_then(|header| std::str::from_utf8(header).ok())
        .ok_or("invalid Git blob header")?;
    let mut fields = header.split(' ');
    let (Some(actual), Some("blob"), Some(size), None) =
        (fields.next(), fields.next(), fields.next(), fields.next())
    else {
        return Err("invalid Git blob header".into());
    };
    if !actual.eq_ignore_ascii_case(id) {
        return Err("unexpected Git blob id".into());
    }
    let size: u64 = size.parse().map_err(|_| "invalid Git blob size")?;
    buffer.clear();
    let content = responses.take(size.saturating_add(1)).read_to_end(buffer);
    content.map_err(unreadable)?;
    if buffer.len() as u64 <= size || buffer.pop() != Some(b'\n') {
        return Err("truncated Git blob".into());
    }
    Ok(())
}

#[cfg(test)]
#[expect(clippy::disallowed_methods, reason = "A test prepares its files.")]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_batch_responses() {
        let id = "a".repeat(40);
        let read = |response: String| read_blob(&mut response.as_bytes(), &id, &mut Vec::new());
        assert!(read(format!("{id} blob 2\nab\n")).is_ok());
        assert!(read("bad\n".into()).is_err());
        assert!(read(format!("{id} missing\n")).is_err());
        assert!(read(format!("{} blob 2\nab\n", "b".repeat(40))).is_err());
        assert!(read(format!("{id} blob 2\nab")).is_err());
        assert!(read(format!("{id} blob 3\nab")).is_err());
        assert!(read(format!("{id} blob 1\nab\n")).is_err());
    }

    #[test]
    fn reads_initial_staged_raw_blob() {
        let dir = tempfile::tempdir().unwrap();
        let checked = |args: &[&str]| start(dir.path(), args).unwrap().checked().unwrap();
        checked(&["init", "-q"]);
        std::fs::write(dir.path().join("file"), b"raw\n").unwrap();
        checked(&["add", "file"]);
        let (before, after) = snapshots(dir.path(), &ReviewSource::Staged).unwrap();
        assert!(before.files.is_empty());
        let mut blobs = Blobs::open(dir.path()).unwrap();
        let mut buffer = b"old content".to_vec();
        blobs.request(&[&after.files["file"]]).unwrap();
        blobs.read(&after.files["file"], &mut buffer).unwrap();
        assert_eq!(buffer, b"raw\n");
    }

    #[test]
    fn rejects_invalid_index_records() {
        let before = Snapshot::default();
        assert!(staged(&before, b"bad\0").is_err());
        assert!(staged(&before, b":100644 000000 abc def U\0file\0").is_err());
    }

    #[test]
    fn rejects_bad_object_ids_and_paths() {
        let mut snapshot = Snapshot::default();
        let mut add = |id: &str, path: &str| insert(&mut snapshot, "100644", id, path.as_bytes());
        for length in [40, 64] {
            let id = "a".repeat(length);
            add(&id, &format!("file-{length}")).unwrap();
            assert!(add(&id, &format!("file-{length}")).is_err());
            assert!(add(&id, "").is_err());
            assert!(add(&"g".repeat(length), "other").is_err());
            assert!(add(&"a".repeat(length - 1), "other").is_err());
        }
    }
}
