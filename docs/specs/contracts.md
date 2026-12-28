# Public contracts

The [guides](../../crates/kokoronome/guides/) own what a user runs and sees, including options, selectors, section IDs, and exit codes.
This document owns what they leave out: JSON shapes, diagnostic codes, and the safety rules that the code must keep.

Kokoronome links Markdown sections to whole files.
It has no language parsers, editor integration, annotations in code, or link manifest, and it does not judge whether text and code agree.

<!-- @code crates/kokoronome/src/cli.rs -->
<!-- @code crates/kokoronome/src/output.rs -->
<!-- @code crates/kokoronome/src/query.rs -->

## Output model

`links --json` and `unlinked --json` print one `Graph`:

```ts
type Graph = {
  nodes: Node[];
  edges: { source: string; target: string }[];
  diagnostics: Diagnostic[];
  complete: boolean;
  contents?: { id: string; path: string; start_line: number; end_line: number; text: string }[];
};
type Node = {
  id: string; // root-relative path, or path#parent/child for a section
  kind: "code" | "section" | "preamble"; // preamble: unlinked text before the first heading, path#@preamble
  path: string;
  title?: string;
  level?: number;
  parents: string[];
  line: number;
  end_line: number;
  content?: { block: string; start_line: number; end_line: number };
  children?: Node[];
  regions?: { start_line: number; end_line: number }[]; // unlinked Markdown regions
};
type Diagnostic = {
  code: string;
  path: string; // root-relative; empty when no file applies
  line?: number;
  message: string;
  candidates?: string[]; // section IDs offered when a section selector matches nothing
};
```

- `validate --json` prints `diagnostics` and a `summary` with `files`, `links`, `errors`, and `complete`.
- IDs and ordering are deterministic.
- `complete` is false when any diagnostic exists.
- `contents` holds each source range once. Overlapping ranges are merged, and each node's `content` points into a block. Text is never truncated, and its bytes are unchanged.
- `unlinked` nests unlinked descendants under their topmost unlinked section. If only a child is linked, `regions` covers the rest of the parent. An invalid link does not count as coverage.

<!-- @code crates/kokoronome/src/output.rs -->
<!-- @code crates/kokoronome/src/project.rs -->

## Diagnostics

| Code             | Meaning                                                                               |
| ---------------- | ------------------------------------------------------------------------------------- |
| `configuration`  | Missing, unreadable, or invalid `kokoronome.config.json`, including unknown keys      |
| `annotation`     | An annotation is interrupted by other content or has no heading to attach to          |
| `link`           | An annotation target is missing, not a managed path, not a code file, or repeated     |
| `selector`       | A selector is invalid or names a file or section that does not exist                  |
| `invalid-path`   | A managed path is not valid UTF-8 or violates the managed-path rules                  |
| `unsafe-path`    | A symlink or reparse point lies inside a managed path; it is reported, never followed |
| `read-directory` | A managed directory could not be read                                                 |
| `read-file`      | A managed file is unreadable, not UTF-8, binary, or changed during the scan           |
| `read-metadata`  | File metadata could not be read                                                       |
| `usage`          | Invalid CLI arguments                                                                 |
| `review`         | Git could not resolve a comparison or supply the requested snapshots                  |

<!-- @code crates/kokoronome/src/config.rs -->
<!-- @code crates/kokoronome/src/project.rs -->
<!-- @code crates/kokoronome/src/paths.rs -->
<!-- @code crates/kokoronome/src/markdown.rs -->

## Managed paths

- Canonicalize the selected root, then reject symlinks and reparse points in every path below it, including ancestors. The one exception is a parent of a Skill directory, which may be a link that resolves inside the root.
- Every path, including `kokoronome.config.json`, must match its directory entry exactly, even on a file system that ignores case.
- Reject Windows drive prefixes on every platform. Reject other colons on Windows only, where they name alternate data streams.
- Never read Git metadata. Other hidden paths follow the configuration.

<!-- @code crates/kokoronome/src/review.rs -->
<!-- @code crates/kokoronome/src/snapshot.rs -->

## Review unchanged sections

- `--staged` compares `HEAD` with the index. An unborn branch has an empty baseline. Intent-to-add entries are excluded. An unmerged entry inside the root is an error.
- `--base <revision>` compares the merge base of the revision and `HEAD` with `HEAD`.
- The newer snapshot supplies the configuration, links, and content. The working tree is ignored.
- A code file changed if its blob ID differs at the same path. A new path counts as changed.
- A section is unchanged if its bytes are the same as in the section with the same ID, from its heading through its descendants. Annotations of the next section do not count.
- If a duplicate heading renumbers a section or its ancestor, match by ancestor titles and text instead, but only if that match is unique in both snapshots.

JSON has `candidates`, `diagnostics`, and `complete`.
Each candidate has `id`, `path`, one-based `line` and `end_line`, sorted unique `changed_code` paths, and `content` when requested.
Candidates are sorted by ID.

<!-- @code crates/kokoronome/src/lifecycle.rs -->
<!-- @code crates/kokoronome/src/cli_lifecycle.rs -->
<!-- @code crates/kokoronome/src/docs.rs -->

## Project assets

- The Skill says when to use Kokoronome and points to `kokoronome docs`. Detail belongs in the guides.
- A record inside the Skill directory lists the installed files by relative path and content hash. `deinit` removes only files whose hash matches the record. `init --force` may replace any recorded file, even an edited one. An invalid record, an escaping path, or a symlink authorizes nothing.
- A Skill directory with user files but no valid record is a conflict. `init` stops and leaves it unchanged.
- `init` never proposes a directory that contains an entry discovery would skip, because `validate` would report it.
- `init` and `deinit` check every target against the shown plan before the first write, and write nothing if one differs.
- Each file changes atomically through a temporary file in the same directory, which keeps the permissions of the original.
- A failed run reports what changed, and a rerun finishes the rest. `init` writes the record before the Skill file. `deinit` rewrites documentation first, removes each record after the files it covers, and removes the configuration last.
- A file named exactly `.kokoronome-tmp-<digits>-<digits>-<digits>` in a Skill directory is left over from an interrupted write. `init` and `deinit` remove it unless the record lists it.

## Release integrity

Each release has executables for Linux x64 and ARM64 (static musl), macOS x64 and ARM64, and Windows x64, and a `SHA256SUMS` file.
The **Release vNext** GitHub Actions workflow builds them from `main` and attests their provenance.
To verify a download, get `SHA256SUMS` from the same release and run:

```sh
gh attestation verify kokoronome-<target> --repo salan70/kokoronome \
  --signer-workflow salan70/kokoronome/.github/workflows/release-vnext.yml \
  --source-ref refs/heads/main
sha256sum -c --ignore-missing SHA256SUMS # macOS: shasum -a 256 -c --ignore-missing SHA256SUMS
```

For 0.18.0 and earlier, use the name `docbridge` in place of `kokoronome` in this command.

The executables are not signed or notarized for macOS, and no minimum OS version is tested.
