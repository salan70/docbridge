# Module architecture

The `kokoronome` crate is the CLI and its library. The unpublished `xtask` crate holds release and repository checks. Neither depends on the other.

<!-- @code crates/kokoronome/src/cli.rs -->
<!-- @code crates/kokoronome/src/main.rs -->
<!-- @code crates/kokoronome/src/lib.rs -->

## Entry point

Only `main.rs` touches stdin, the terminal, and process exit. The library returns text and an exit code.
Clippy rejects `print!` and `std::process::exit` in the library, but not `std::io::stdout().write_all`, so check for that in review.

To add a command, update the `Invocation` enum, the parser, and `HELP` in `cli.rs`, and the Commands guide.

<!-- @code crates/kokoronome/src/config.rs -->
<!-- @code crates/kokoronome/src/project.rs -->
<!-- @code crates/kokoronome/src/paths.rs -->
<!-- @code crates/kokoronome/src/markdown.rs -->
<!-- @code crates/kokoronome/src/model.rs -->
<!-- @code crates/kokoronome/src/query.rs -->
<!-- @code crates/kokoronome/src/output.rs -->

## Queries

`project.rs` scans the files that `config.rs` selects and parses them with `markdown.rs`. `query.rs` builds a graph from the scan, and `output.rs` renders it.
Every read of a managed file goes through `paths.rs`, which owns path safety. `lifecycle.rs` resolves the target of each write through it too.

<!-- @code crates/kokoronome/src/snapshot.rs -->
<!-- @code crates/kokoronome/src/review.rs -->

## Git review

`snapshot.rs` is the only module that runs Git. `review.rs` builds the same section IDs and links from Git blobs as a scan does from the working tree.

<!-- @code crates/kokoronome/src/lifecycle.rs -->
<!-- @code crates/kokoronome/src/cli_lifecycle.rs -->
<!-- @code crates/kokoronome/src/docs.rs -->

## Lifecycle and guides

`lifecycle.rs` owns `init`, `deinit`, and the text of the distributed Skill. `docs.rs` embeds the guides.

<!-- @code crates/xtask/src/main.rs -->
<!-- @code crates/xtask/src/release.rs -->

## Repository automation

`xtask` implements `just release`, `just skill-check`, `just content-check`, and the `commit-msg` hook.
