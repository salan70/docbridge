# Module Architecture

This document maps the crates and modules of the Cargo workspace and the
direction their dependencies may point.

## Crates

| Crate              | Owns                                                                                           | Workspace deps |
| ------------------ | ---------------------------------------------------------------------------------------------- | -------------- |
| `crates/docbridge` | The `docbridge` executable and its library: commands, project scanning, queries, and lifecycle | none           |
| `crates/xtask`     | Unpublished release version maintenance                                                        | none           |

<!-- @code crates/docbridge/src/cli.rs -->
<!-- @code crates/docbridge/src/main.rs -->
<!-- @code crates/docbridge/src/lib.rs -->

## Entry point and commands

`main.rs` reads the process arguments, stdin, and the terminal confirmation,
and delegates everything else to the library. `cli.rs` owns argument parsing,
the `Command` enum, the `HELP` text, exit codes, and dispatch.

`main.rs` owns terminal I/O and process exit. The library captures Git output
without writing to the terminal or ending the process. Clippy enforces the
narrower part of that rule:
`#![deny(clippy::print_stdout, clippy::print_stderr, clippy::exit)]` in `lib.rs`
makes the `print!`/`eprint!` macro family and `std::process::exit` fail
`just lint`. Direct writes such as `std::io::stdout().write_all` are not linted
and stay a review rule.

<!-- @code crates/docbridge/src/config.rs -->
<!-- @code crates/docbridge/src/project.rs -->
<!-- @code crates/docbridge/src/paths.rs -->
<!-- @code crates/docbridge/src/markdown.rs -->
<!-- @code crates/docbridge/src/model.rs -->

## Project model

- `config.rs` loads and validates `docbridge.config.json`, rejecting unknown
  keys.
- `paths.rs` holds the path safety that discovery and the lifecycle share: it
  never follows symlinks or reparse points and requires each existing path
  component to match its directory entry exactly. Working tree reads go
  through it; the lifecycle's writes resolve their target through it first.
- `project.rs` discovers the managed files under the selected root without
  following symlinks, parses each Markdown file, assigns section IDs, and
  resolves annotation targets.
- `markdown.rs` turns one Markdown file into sections and attached
  annotations, skipping fenced code, HTML comments, and raw HTML blocks.
  `model.rs` holds the types it returns.

These modules perform no output formatting.

<!-- @code crates/docbridge/src/query.rs -->
<!-- @code crates/docbridge/src/output.rs -->

## Queries and output

`query.rs` builds the `links` and `unlinked` graphs from a scanned project.
`output.rs` defines the graph and diagnostic types, their JSON serialization,
and the text rendering of a graph.

<!-- @code crates/docbridge/src/snapshot.rs -->
<!-- @code crates/docbridge/src/review.rs -->

## Git review

`snapshot.rs` runs Git and maps paths to object IDs for the two snapshots.
`review.rs` selects managed blobs using the target configuration and builds
the same section IDs and edges as a working tree scan. It groups changed
paths by unchanged section using the [review rules](../specs/vnext-contracts.md#review-unchanged-sections).

<!-- @code crates/docbridge/src/lifecycle.rs -->
<!-- @code crates/docbridge/src/cli_lifecycle.rs -->
<!-- @code crates/docbridge/src/docs.rs -->

## Lifecycle and guides

- `lifecycle.rs` implements `init` and `deinit`; `cli_lifecycle.rs` adapts it
  to the command line.
- `docs.rs` embeds the guides under `crates/docbridge/guides/` and serves
  `docbridge docs`.

<!-- @code crates/xtask/src/main.rs -->
<!-- @code crates/xtask/src/release.rs -->

## Repository automation

`xtask` owns `release`, the `skill-check` comparison, the `commit-msg` hook's
subject check, and `content-check`, which rejects credentials and conflict markers
in the Git index. Both crates inherit the root `Cargo.toml`
`[workspace.package]` version, the only version `release` sets.
