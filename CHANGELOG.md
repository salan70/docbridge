# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.20.0] - 2026-12-29

### Changed

- **Breaking:** The tool is now named docbolt. The command, the crate, and the
  release files are named `docbolt`, the configuration file is
  `docbolt.config.json`, and the Skill is installed in `.agents/skills/docbolt/`.
  The Kokoronome and DocBridge names are not read. Follow
  [Upgrade from an earlier name](README.md#upgrade-from-an-earlier-name).
- The error for an invalid path in `docbolt.config.json` names the line and column.
- `validate`, `links`, `unlinked`, and `review` take less time and memory. The gain
  grows with the project, because the work no longer grows with the square of the
  number of files and sections.
- `links --include-content` reports `read-file` for a file that changes while the
  command runs.

### Fixed

- `links --stdin --help` and `unlinked --stdin --help` print the help at once. They
  used to wait for standard input first.
- `init` writes the configuration that you confirmed. It used to scan the project
  again after the confirmation, so files added in between changed the result.
- An HTML comment marker after other text on its line, such as in inline code, no
  longer hides the headings and links below it. `validate` used to pass even if a
  hidden link was broken.

## [0.19.0] - 2026-12-27

### Changed

- **Breaking:** DocBridge is now Kokoronome. The command, the crate, and the
  release files are named `kokoronome`, the configuration file is
  `kokoronome.config.json`, and the Skill is installed in
  `.agents/skills/kokoronome/`. The old names are not read. Follow
  [Upgrade from DocBridge](https://github.com/salan70/docbridge/blob/v0.19.0/README.md#upgrade-from-docbridge).
- `links` and `unlinked` accept absolute selectors within the project root.
- The README and embedded guides are shorter.
- When `init` finds a Skill that it did not install, the error now says to move
  or delete that directory.

### Removed

- The embedded `migration` and `troubleshooting` guides. The README links to the
  last version of the migration guide for users of the npm package.

### Added

- `kokoronome review --staged` and `kokoronome review --base <revision>` list
  unchanged Markdown sections linked to code changed in the index or on a branch.

### Security

- Update `serde_json` to 1.0.157, which fixes RUSTSEC-2026-0649,
  RUSTSEC-2026-0650, and RUSTSEC-2026-0659.

## [0.18.0] - 2026-11-26

### Added

- `docbridge links --ignore-unmanaged` skips selectors naming paths outside
  the configured managed set — files, directories, and `file#section` —
  without a `selector` diagnostic, so a branch diff can feed `links` directly:
  `git -c core.quotePath=false diff --name-only --diff-filter=d origin/main...HEAD | docbridge links --stdin --ignore-unmanaged`.
  Missing sections on managed files still list candidate IDs; missing or
  unreadable managed files and unsafe paths are still reported.
- A `links` section selector that matches no section now lists candidate
  section IDs from the same file — indented under the diagnostic text, and as
  a `candidates` array in `--json` diagnostics.
- `docbridge links --sections` lists the section IDs of the selected files
  without traversing link edges.
- `docbridge unlinked` accepts the `links` selectors — files, directories,
  globs, and `document.md#section` IDs — plus `--stdin` and
  `--ignore-unmanaged`, scoping the report to the selected files and
  subtrees. A file or directory selection includes the file's preamble; a
  section selection reports only that subtree. `--include-content` and
  `--sections` remain usage errors.
- `docbridge links` accepts an existing directory path, `dir` or `dir/`, as a
  selector equivalent to `dir/**`: it selects the discovered managed files
  under the directory recursively, both as an argument and through `--stdin`.
- `docbridge --version` (`-V`) prints the installed version on one line, and
  `docbridge help` prints the command list (`docbridge help <command>` equals
  `docbridge <command> --help`).
- The Automation guide includes a copyable GitHub Actions step that installs a
  pinned release, verifies its checksum, and runs `docbridge validate`.

### Changed

- `docbridge links` text output marks every explicitly selected code file
  with its incoming sections as an indented `<- <section>` line, or
  `(no incoming links)` when none exists, so multi-file, directory, and glob
  selections stay readable. Output without selectors keeps the whole-project
  layout.
- `docbridge links` now explains why a selector's file is not a discovered
  managed file: the `selector` diagnostic lists the applicable reasons —
  the path is outside every `include.code.paths` entry, its extension is
  missing from `include.code.extensions`, an `exclude.code` pattern matches
  it, or, for a `.md` path, it is outside every `include.docs` entry — and
  points to `docbridge.config.json` and `docbridge docs show configuration`.
  A `file#section` selector on an unmanaged file reports the same diagnostic
  instead of `section does not exist`.
- `docbridge init` proposes a shorter candidate configuration on real
  projects: `include.code.extensions` lists extensions from a fixed list of
  common source-file extensions and init reports the top skipped extensions
  with file counts so more can be added by hand, `include.docs` names each
  outermost directory containing Markdown files instead of every file, and
  `include.code.paths` drops directories already covered by `.`.
- `docbridge.config.json` must be spelled exactly as its directory entry, as
  every managed path already is. On a case-folding file system such as default
  macOS APFS, a differently cased name such as `Docbridge.config.json` is now a
  configuration error instead of being read.

### Fixed

- The README and Getting started guide no longer describe the published native
  release as pending.
- The generated DocBridge Skill tells agents to look for how the project
  provides the CLI when `docbridge` is not on `PATH`.
- `docbridge init`, `init --force`, and `docbridge deinit` now manage a Skill
  whose skills directory is reached through links when every link is an
  ancestor of the Skill directory and resolves inside the project — the
  `.agents/skills -> ../.claude/skills` layout used to share one skills tree
  between agents. Both Skill locations resolving to the same directory share
  one managed Skill instead of failing. A link inside the Skill directory and
  an ancestor link resolving outside the project are still rejected, and those
  errors now name the linked component, point to a remedy, and end with a
  newline. `deinit` refuses a link inside the resolved Skill directory instead
  of preserving it, and a requested Skill path whose spelling differs from its
  directory entry is rejected even on case-folding file systems.

## [0.17.0] - 2026-10-29

This release replaces the npm package with a native DocBridge CLI written in
Rust. It is a breaking change with no compatibility layer and no automatic
conversion. Migrate an existing project with the Migration guide:
`docbridge docs show migration`, or
[`crates/docbridge/guides/migration.md`](https://github.com/salan70/docbridge/blob/f6621133f1d49614a1ee4f350d07fd93c446984e/crates/docbridge/guides/migration.md).

### Changed

- DocBridge is a single native executable for Linux x64 and ARM64 (static
  musl), macOS x64 and ARM64, and Windows x64. It no longer needs Node.js, Bun,
  or a language runtime, and it is distributed through GitHub Releases and the
  repository's Nix flake instead of npm. Each release executable carries a
  GitHub build provenance attestation and is listed in `SHA256SUMS`; see
  [Install](README.md#install) to verify a download.
- Links are file-level and declared only in Markdown: a standalone
  `<!-- @code path -->` line before a heading links that section to a whole
  code file. Sections are addressed as `document.md#parent/child`.
- `docbridge.config.json` selects code by `include.code.paths` and
  `include.code.extensions`, and docs by `include.docs`, with an optional
  `exclude.code`. Language-keyed `include.code.<language>` entries, `$schema`,
  and any other unknown key are errors.
- `docbridge init` installs the agent Skill under `.agents/skills/docbridge/`
  (and `.claude/skills/docbridge/` with `--claude`) with an ownership record.
  An older Skill without that record must be removed by hand first.

### Added

- `docbridge validate` checks configuration, annotations, and link targets.
- `docbridge links` shows the direct links of files, globs, or sections, with
  `--include-content` for complete, untruncated text.
- `docbridge unlinked` lists code files and Markdown regions that no link
  covers.
- `docbridge deinit` removes DocBridge's project assets after showing a
  complete plan and asking for confirmation. `init` and `deinit` change each
  file atomically; if a run fails partway, it lists the files that changed and
  those that did not, and running the same command again finishes the rest.
- `docbridge docs` shows the bundled English guides offline.

### Removed

- The `check`, `related`, `context`, `graph`, `init-with-agent`, `lsp`, and
  `upgrade` commands, and the `related --gate` and `check --audit` modes. There
  are no aliases; see the Migration guide for the replacements.
- Symbol-level links: `@code path#Symbol` targets are errors, and `@doc`
  annotations in code and `docbridge.links.json` link manifests are ignored.
- The language scanners and their runtime requirements (Swift, Dart, Rust, Go,
  Python, Ruby, and Java workers), and the published JSON Schemas.
- The Language Server and the VS Code-compatible editor extension.

## [0.16.0] - 2026-10-12

### Added

- A language entry under `include.code` accepts an optional `exclude` array.
  Matched files that an `exclude` pattern selects are not managed, such as
  Flutter's `*.g.dart` and `*.freezed.dart` files.

## [0.15.0] - 2026-10-12

### Added

- `doc_anchor_not_found` suggests the closest anchor in the same Markdown file
  with `Did you mean`, for both `@doc` annotations and link manifest entries.
  Anchors in other doc files are not suggested, and no suggestion is added when
  no anchor is close enough.

## [0.14.0] - 2026-10-08

### Changed

- A heading anchor keeps `_`, as GitHub's heading slugs do. Before, `_` became
  `-`, so `### title_definitions` gave `#title-definitions`; it now gives
  `#title_definitions`. A link written with the old `-` form now produces
  `doc_anchor_not_found`; change it to match the heading, such as
  `#title_definitions`.

## [0.13.1] - 2026-10-06

### Fixed

- A worker that a scan started no longer outlives the CLI. On POSIX systems
  each worker runs in its own process group, a time or output limit kills the
  whole group, and `check`, `related`, `context`, and `graph` kill their
  running workers when the CLI receives `SIGINT`, `SIGTERM`, or `SIGHUP`
  during a scan, then end by that signal. Before, a worker that ran past the
  CLI, or a process the worker started, could keep running.

## [0.13.0] - 2026-10-01

### Added

- Java is a first-party code language. Configure `include.code.java` with
  `.java` patterns and put `@doc` in the Javadoc comment of a class,
  interface, enum, record, annotation type, method, constructor, field, or
  enum constant. The bundled worker runs on the JDK 17 or later installed on
  the machine, on any platform, and parses with the JDK's own `jdk.compiler`
  module; it never compiles, loads, or runs project code. Canonical IDs are
  dot-qualified without the package, and methods and constructors add their
  parameter types (`AuthService.login(String,char[])`,
  `AuthService.AuthService(Authenticator)`), so each overload is its own
  endpoint. Visibility accepts `public`, `protected`, `package`, and
  `private` and defaults to `public`; interface members without a modifier
  are `public`. Projects that run `javadoc` with `-Xdoclint` register the tag
  with `-tag doc:a:"DocBridge:"`.
- `scanners.java.command` or `DOCBRIDGE_JAVA_RUNTIME` names the JDK's `java`;
  otherwise DocBridge uses `java` on `PATH`. A missing or too-old JDK, or a
  Java runtime without `jdk.compiler` such as a JRE, is
  `code_scanner_unavailable` naming what was found.
- The VS Code extension activates for Java files, and `docbridge init`
  proposes `src/main/java` when it holds Java files, else `src`.

## [0.12.0] - 2026-10-01

### Added

- JavaScript is a first-party code language. Configure
  `include.code.javascript` with `.js`, `.jsx`, `.mjs`, or `.cjs` patterns and
  put `@doc` in the JSDoc comment of an exported declaration or a member of an
  exported class. The built-in TypeScript scanner reads these files, so the
  declarations, canonical IDs, and `visibility` values match TypeScript, and
  JSX parses in every JavaScript file. CommonJS assignments such as
  `module.exports = ...` are not endpoints; an `@doc` on one is
  `unsupported_declaration`.
- `include.code.typescript` accepts `.tsx`, `.mts`, and `.cts` patterns, and
  `.d.mts` and `.d.cts` declaration files are skipped like `.d.ts`. JSX parses
  in `.tsx` files, and hover and `context` fence their declarations as `tsx`.
- Python is a first-party code language. Configure `include.code.python` and
  put `@doc` in the docstring of a `def`, `async def`, or `class`, or in the
  `#` comment block above it. The bundled worker runs on the CPython 3.10 or
  later installed on the machine, on any platform, and parses with the
  standard library alone; it never imports project code. Canonical IDs are
  dot-qualified (`AuthService.login`), and a property's accessors and an
  `@overload` group each share one endpoint. Visibility defaults to `public`;
  `private` adds names that start with `_`.
- Ruby is a first-party code language. Configure `include.code.ruby` and put
  `@doc` in the `#` comment block above a `class`, `module`, constant, or
  method. The bundled worker runs on the CRuby 3.3 or later installed on the
  machine with its bundled Prism parser. Canonical IDs use `::` between
  constants and `.` before a method (`Auth::Service.login`, and
  `Auth::Service.self.build` for a singleton method). Visibility follows
  `private`, `protected`, and `public` calls and defaults to `public`.
- An optional top-level `scanners` key names the interpreter that runs the
  Python or Ruby worker, for example
  `"scanners": { "python": { "command": ["/opt/py/bin/python3"] } }`. Without
  it, `DOCBRIDGE_PYTHON_RUNTIME` or `DOCBRIDGE_RUBY_RUNTIME` can name one, and
  otherwise DocBridge tries `python3` and then `python` (`py -3` and then
  `python` on Windows), and `ruby`, on `PATH`. A missing or too-old interpreter
  is `code_scanner_unavailable` naming what was found, and a configured
  interpreter is never replaced by another.
- The VS Code extension activates for JavaScript, JavaScript React, Python,
  and Ruby files. `docbridge init` proposes JavaScript and TypeScript source
  roots for every suffix, `src/` and each top-level Python package, and Ruby's
  `lib/` and `app/`.

### Changed

- A scan sends every file of a worker-backed language to its scanner in one
  request instead of starting a process per file, which speeds up checking
  large Swift, Dart, Rust, and Go projects. A failed request reports its
  diagnostic on every file it carried, and each request may run for 30
  seconds plus 1 second per file.
- The editor language server rescans in the background: it keeps answering
  hover, definition, and references from the last completed scan, rescans only
  files that changed, and drops a scan that a newer edit made stale.

## [0.11.0] - 2026-09-30

### Added

- Go is a first-party code language. Configure `include.code.go`, put `@doc`
  in the doc comment of a package-level `func`, `type`, `const`, or `var`, a
  receiver method, or an interface method, and link back with `@code`. The
  bundled `docbridge-go-scanner` worker (same platforms as Swift, Dart, and
  Rust) uses the Go standard library parser only. Visibility defaults to
  `exported`; `unexported` opts in unexported names, and a method is exported
  only when both its name and its receiver or interface type name are.
  Canonical IDs use `Type.Method` without type parameters. An `@doc` above a
  `const (` / `var (` / `type (` group keyword or above a spec that declares
  several names is `unsupported_declaration`. The VS Code extension activates
  for Go files, and `docbridge init` proposes the conventional `cmd/`,
  `internal/`, and `pkg/` layout.

## [0.10.1] - 2026-09-28

### Fixed

- `code_parse_error` for Swift, Dart, and Rust files now points at the first
  syntax error the parser found and includes the parser's message. Before, it
  always pointed at line 1, column 1 with a generic message.
- TypeScript link diagnostics such as `duplicate_link`, `doc_file_not_found`,
  and `doc_backlink_not_found` now point at the `@doc` target that caused
  them, as they already did for Swift, Dart, and Rust. Before, they pointed at
  the declaration below the comment. TypeScript symbols now report the start
  of their name, matching the other languages.
- Editor hover from a Markdown heading shows the linked declaration's whole
  signature without its doc comment, fenced in the declaration's language.
  Before, it showed only one line, always fenced as TypeScript.
- `context`, `graph --include-content`, and hover no longer include text past
  the end of a declaration that starts mid-line and ends on the same line,
  such as a declaration after a one-line doc comment followed by its body.

## [0.10.0] - 2026-09-28

### Changed

- Each release is now published when a pull request labeled
  `release: patch`, `release: minor`, or `release: major` merges, instead of
  from a dedicated release branch. A release still ships the npm package with
  provenance, a `vX.Y.Z` tag, and a GitHub Release built from this changelog.
  The CLI, the scanners, and the editor extension behave as in 0.9.0.

## [0.9.0] - 2026-09-23

### Added

- An optional root file `docbridge.links.json` declares links without any
  annotation in code or Markdown, for projects that do not accept
  tool-specific markers in their source files. One entry declares both
  directions, so DocBridge checks only that both targets exist and reports no
  missing backlink. `check`, `related`, `context`, `graph`, `--audit`, and
  editor navigation treat a declared link like an annotated one, and both
  styles can be used in one project. A `code` target can name a type member in
  all four supported languages. Annotation linking remains the recommended
  style, and a declared link is invisible to a reader of either file, so
  `related --gate` in continuous integration is the remaining safety net.
- `code_symbol_not_found` reports a manifest `code` target whose file is in
  scope but whose canonical ID does not exist, located at the manifest entry
  and carrying a `Did you mean` suggestion.
- `docbridge upgrade` reports version drift and reconciles managed agent
  assets. `--check` is a read-only diagnostic covering the installed version,
  the latest stable release, package-manager upgrade guidance, the managed
  `docbridge` skill state, leftover legacy skill directories, symlinks, and
  locally modified files. `--dry-run` prints the full plan, and `--force`
  replaces the managed skill and removes only the five known legacy skill
  directories when they are ordinary directories reached through ordinary
  directories. Every path component below the project root is checked, so a
  symlinked `.agents/skills` or `.claude/skills` can never route a write or a
  removal outside the selected project. Symlinks and regular files carrying a
  legacy name are reported and preserved, replacing the managed skill reproduces
  the packaged template exactly, destructive operations require `--yes` or an
  interactive confirmation, and configuration, hooks, CI recipes, and user files
  are never touched.
- Human-readable terminal invocations print one stderr notice when a newer
  stable release is published on npm. The lookup uses a bounded timeout and a
  daily per-user cache, fails silently offline, and is suppressed in CI, for
  `--json` output, for `lsp` and `upgrade`, for non-TTY output, and when
  `DOCBRIDGE_NO_UPDATE_CHECK=1` is set. That variable also stops `upgrade` from
  contacting the registry. Command stdout and exit codes are unchanged. Upgrade
  guidance is derived from the project the command acted on (`--root`) and the
  current directory, so a project dependency invoked from elsewhere is not
  mistaken for a global install.
- A documentation hub, matching Japanese task guides, and the read-only
  `just check-docs` structural gate provide a maintained path through user,
  integration, specification, and contributor documentation.

### Changed

- `docbridge docs show` no longer accepts the 0.8.0 names `linking-workflow`
  and `link-review`, or the older names `annotations` and `agent-integration`.
  Use `linking` for the first three and `automation` for `agent-integration`.
  Projects with a 0.8.0 `docbridge` skill should refresh it with
  `docbridge upgrade --force` because that skill calls the removed names.
- Packaged user documentation is consolidated into six task-oriented names:
  `getting-started`, `configuration`, `linking`, `commands`, `automation`, and
  `troubleshooting`.
- `just vscode-lsp` and `just cursor-lsp` build their VSIX with the same
  implementation release packaging uses, in a local mode that requires only the
  host platform's staged scanner binaries. Release packaging still requires
  every supported platform.

### Fixed

- The locally installed editor extension shipped a raw `src/` tree without
  `ajv` or `schemas/`, which the bundled server's imports need, so its language
  server could not start. Both installation helpers and release packaging now
  ship the same bundled server. `just verify-vsix` additionally initializes the
  packaged language server outside the checkout, exercises a linked
  TypeScript/Markdown fixture, and rejects an artifact carrying a source tree or
  test files.
- A type error in the editor client now fails required CI. `just verify` and the
  CI gate run `just typecheck-extension`, which covers the separate TypeScript
  project the root `tsconfig.json` excludes.

## [0.8.0] - 2026-08-18

### Added

- The VS Code-compatible extension `salan70.docbridge` is published on Visual
  Studio Marketplace.
- Packaged user docs now cover linking workflow and semantic link review
  (`docbridge docs show linking-workflow`, `docbridge docs show link-review`),
  plus supported and unsupported `@doc` declaration forms, the heading-anchor
  algorithm, and named link-authoring diagnostic codes.
- Human-readable `docbridge check` output ends with a pointer to
  `docbridge docs show troubleshooting`. `check --json` is unchanged.

### Changed

- `docbridge init` and `docbridge init-with-agent` install one skill,
  `docbridge`, instead of the five companion skills. The skill routes adopt,
  discover-and-link, annotate, review, and sync work; facts about the binary
  come from `docbridge docs show`.

### Fixed

- `just package-vsix` bundles `vscode-languageclient` into the editor client.
  Packaging with `--no-dependencies` previously omitted the module, so the
  installed VSIX failed to activate.
- `docs/user/annotations.md` no longer claims GitHub-style numeric suffixes for
  duplicate headings. Duplicate anchors in one file are `duplicate_doc_anchor`.

### Upgrading

- Existing installs keep the five legacy skill directories
  (`docbridge-adopt`, `docbridge-annotate`, `docbridge-link`,
  `docbridge-review`, `docbridge-sync`) until `docbridge init --force` is run.
  Review locally edited copies first. Symlinked skill directories are reported
  and left untouched.

## [0.7.0] - 2026-08-16

### Added

- Rust is a first-party code language. Configure `include.code.rust`, place
  `@doc` in `///` / `//!` / `/** */` comments on modules, structs, enums, free
  functions, and inherent `impl` methods, and check links with the bundled
  `docbridge-rust-scanner` worker (same platforms as Swift/Dart). Default
  visibility is `pub` only; set `visibility` to include `private` for
  non-`pub` items. Canonical IDs use Rust path style (`Type::method`).
- `docbridge docs list [--json]` and `docbridge docs show <name>` provide six
  task-oriented, version-matched guides from the installed npm package, with
  packed-package smoke coverage under Node.js and Bun.
- CLI invocation errors now list valid commands, suggest close command names,
  and include runnable command-specific recovery guidance. Missing check
  configuration also points to `docbridge init` and `docbridge init-with-agent`.
- TypeScript type members can be link endpoints, closing the last functional
  asymmetry with Swift and Dart. `@doc` on a class method, property, getter,
  setter, constructor, or static member, on an interface member, or on a member
  of a type alias written directly as an object type literal resolves to a
  type-qualified endpoint such as `AuthService.login`. Canonical IDs carry no
  parameter signatures: overload groups and getter/setter pairs each describe
  one member and collapse to one endpoint, and a collision — including a static
  and an instance member of the same name — reports `duplicate_code_symbol`.
  Only identifier-named members qualify, because a link target is
  `file#fragment` with one `#` and no whitespace.
- `include.code.typescript.visibility` accepts `public`, `protected`, and
  `private`, defaulting to `public` and `protected`. It scopes type members
  only; top-level declarations remain scoped by `export`.

### Changed

- Scanner worker request and response payloads now have a published JSON Schema,
  and malformed nested worker output fails explicitly instead of degrading into
  incomplete scan data. Graph and context output schemas share their diagnostic
  definitions and are checked against real CLI output. The configuration schema
  now matches the CLI's per-language suffix and visibility rules.
- `docbridge context` and `docbridge graph --include-content` strip the common
  leading indentation from an extracted declaration, so a type member reads at
  its own level. Output for top-level declarations is unchanged.
- A `@doc` on a TypeScript type member was previously collected by nothing and
  silently ignored. It is now a real annotation, so an existing one can surface
  link diagnostics — `invalid_link_target`, `doc_file_not_found`,
  `doc_anchor_not_found`, `doc_backlink_not_found` — that were always latent,
  and an annotation on a `private` member becomes `unsupported_declaration`.
  `check --audit` output is unchanged: members never count as
  `undocumented_symbol`.
- `docbridge check --audit` reports `unlinked_doc_section`, a warning for
  in-scope documentation sections that carry no `@code` annotation. It is the
  documentation-side counterpart to `undocumented_symbol`, so the audit now
  covers both directions of the link graph. Reporting is rolled up over the
  heading tree: only the topmost heading of a fully unannotated subtree is
  reported, and a heading is treated as annotated whenever a `@code` comment is
  attached to it, even if that annotation fails to parse or resolve. Empty
  headings create no anchor and are never reported, but they still close the
  section before them, so a deeper heading following one is a separate region
  rather than a suppressed descendant. Runs
  without `--audit` are unaffected, and the diagnostic is a warning, so exit
  codes do not change.

### Fixed

- Swift and Dart scanners now report malformed and duplicate `@doc` targets as
  `invalid_link_target` and `duplicate_link`, matching TypeScript instead of
  silently accepting or discarding the annotations.
- `docbridge graph --include-content` no longer truncates a signature at an
  object type. It cut the rendered text at the first `{`, which for
  `login(options: { verbose: boolean })` produced `login(options: {}`. A
  `signatureRange` already ends where the implementation body begins in every
  language, so no body has to be cut out of it.
- The VS Code extension manifest is version-aligned with the npm package again
  (`0.4.1` had drifted from `0.6.1`), so a checkout of `main` is a valid input
  to `just package-vsix`. Release Prepare now bumps both manifests through
  `scripts/set-release-version.ts` and stages both in the release commit, so a
  CLI release can no longer leave the extension version behind.
- `just package-vsix` bundles the server the VSIX ships with `--target node`,
  matching the npm build. The Bun-targeted bundle it built before still carried
  a `#!/usr/bin/env node` shebang and crashed with `__require is not a function`
  when the packaging flow's own `verify-dist` step executed it.

### Removed

- The agent-hook integration is gone from the product surface: the copyable
  scripts under `examples/hooks/` and the hook recipes in
  `docs/integrations/claude-code.md` and `docs/integrations/codex.md` no longer
  ship. Wiring DocBridge into an agent's `PostToolUse`/`Stop` hooks covered only
  the agents that read those configuration files; the documented guardrail is
  now a Git `pre-commit` hook, which applies to every contributor and every
  tool. Both integration documents survive as skill-installation guides,
  `docbridge context` and `docbridge related --gate` are unchanged, and
  `docbridge docs show agent-integration` describes the Git-hook shape instead.
  Copies already installed in adopters' repositories keep working.

## [0.6.1] - 2026-07-27

### Changed

- The related-gate CI recipe in `docs/integrations/ci.md` now derives the PR
  changed-file list from the checkout (`git diff BASE...HEAD` with
  `fetch-depth: 0`) and falls back to a retried GitHub API call. Outcomes are
  reported as `clean`, `violation`, or `infra-error`, and the sticky comment
  updates on every outcome (including infrastructure failure). Adopters who
  copied the previous recipe must re-copy it and set `fetch-depth: 0` on the
  checkout step; a shallow checkout breaks the new primary path.
- Shipped Swift and Dart scanner executables are now named
  `docbridge-swift-scanner` and `docbridge_dart_scanner`. Paths under
  `dist/bin/<platform>/speclink-*` no longer exist; delete `chmod +x`
  workarounds that hard-coded those names rather than updating the paths.

### Fixed

- Bundled Swift and Dart scanner binaries no longer have to be executable at
  install time. Installers do not reliably preserve the executable bit on files
  under `dist/bin/`, which made `docbridge check` fail on every Swift or Dart
  project; DocBridge now restores the bit on its own bundled scanners when the
  current process cannot execute them. Consumers can remove `chmod +x`
  workarounds from their build recipes. When the bit cannot be restored, or when
  the binary is executable but the filesystem refuses to execute it as a
  `noexec` mount does, `code_scanner_unavailable` now names the cause and the
  remedy instead of surfacing a bare spawn error.

## [0.6.0] - 2026-07-13

### Added

- The npm package now runs on Node.js (>= 22) in addition to Bun: the CLI is
  built for the Node target with a `#!/usr/bin/env node` shebang, so
  `npx docbridge` works without installing Bun. Packaging smoke tests exercise
  the CLI under both runtimes.

## [0.5.2] - 2026-07-12

### Fixed

- Linux x64 release packages now build the Dart scanner with the official Dart
  SDK on Ubuntu 22.04, avoiding Nix store paths and newer glibc requirements
  that made the scanner unavailable on plain Linux hosts.

## [0.5.1] - 2026-07-12

### Removed

- Removed Open VSX from the editor delivery scope and deleted its unused manual
  publishing command; the supported registry target is VS Code Marketplace.

## [0.5.0] - 2026-07-05

### Added

- VS Code-compatible extension packaging and manual publishing support:
  release VSIX generation, VSIX verification, Marketplace/Open VSX publish
  commands, Swift/Dart document activation, and bundled `docbridge lsp`
  startup from the extension package.

### Fixed

- The release publish workflow now restores executable bits on downloaded
  Swift and Dart scanner artifacts before packing the npm tarball, and
  smoke-tests the installed tarball before publishing.

### Changed

- Clarified the current editor delivery state in the English and Japanese
  READMEs, including local VSIX installation and the remaining first-publication
  work for VS Code Marketplace and Open VSX.

## [0.4.1] - 2026-06-21

### Added

- `docbridge init` for CLI-driven first-time setup: repository scope discovery,
  safe `docbridge.config.json` creation, and DocBridge agent skill installation.
- `docbridge init-with-agent` for agent-guided adoption: installs
  `docbridge-adopt` and prints one-shot setup commands without launching an
  agent process.
- `docbridge-adopt` now installs the companion DocBridge skills after adoption
  scope is confirmed.

## [0.4.0] - 2026-06-20

### Added

- npm distribution support for the Bun-only `docbridge` package, including
  `dist/index.js` as the package binary, a runtime package allowlist, dist
  verification, packed-package smoke testing, and release workflow publishing.
- Platform-staged Swift and Dart scanner binary layout under
  `dist/bin/<platform>/`, with initial npm scanner support for `darwin-arm64`
  and `linux-x64`.
- Dart scanner worker support, including analyzer-based `@doc` extraction,
  type/member canonical IDs (without parameter signatures, since Dart has no
  overloading), public-by-naming visibility, and Dart end-to-end
  check/context/graph/LSP integration. The Dart toolchain is provided by the Nix
  dev shell.
- Swift scanner worker support for SwiftPM source checkouts, including
  SwiftSyntax-based `@doc` extraction, type/member canonical IDs, visibility
  filtering, and Swift end-to-end check/context/graph/LSP integration.
- Worker-backed scanner protocol foundation for Swift and Dart adapters,
  including stdin/stdout JSON invocation and scanner availability/failure
  diagnostics.
- `docbridge graph`: prints the resolved link graph as human-readable output or
  as JSON following `schemas/graph-output.schema.json`, including resolvable
  one-way links, pair completeness, optional lightweight node content, and
  diagnostics that do not prevent graph construction.
- Distributable adoption skills under `templates/skills/`: `docbridge-adopt`
  for existing-project setup, `docbridge-link` for docs-first annotation
  candidate confirmation, and `docbridge-review` for whole-graph semantic
  review using `docbridge graph --json --include-content`.

### Changed

- The project, package, command, configuration file, templates, and repository
  URLs were renamed from SpecLink/`speclink` to DocBridge/`docbridge`.
- `docbridge context` and `docbridge graph --json` now carry code language
  metadata for code blocks/nodes so Swift endpoints render and serialize as
  Swift.
- DocBridge's distributable skills are now dogfooded from `.agents/skills/` and
  `.claude/skills/` as symlinks to the canonical `templates/skills/` entries.
- TypeScript scanner endpoints now include `signatureRange` in addition to the
  existing full `declarationRange`, allowing graph consumers to read the
  public JSDoc/signature surface without implementation bodies.

### Fixed

- Worker-backed scanner responses now fail when the returned file list does not
  exactly match the requested files, and worker failures suppress derived link
  diagnostics for the failed file.
- The npm-distributed CLI now resolves its bundled `dist/bin/<platform>` Swift
  and Dart scanner binaries when launched through the `node_modules/.bin`
  symlink, which previously resolved to the wrong directory on Linux and
  reported the scanner as unavailable.

## [0.3.0] - 2026-06-14

### Added

- `speclink context`: prints the content of the counterparts linked from a set
  of input files (positional arguments or newline-separated stdin via
  `--stdin`) — full Markdown sections for doc counterparts, full declarations
  including JSDoc for code counterparts. Default output is Markdown suitable
  for direct injection into an agent prompt; `--json` emits a machine-readable
  report following `schemas/context-output.schema.json`. Extraction is
  best-effort: check diagnostics located in the input files are reported on
  stderr (or in the `diagnostics` field) without affecting the exit code.
- TypeScript scanner: records a `declarationRange` covering each supported
  declaration including its JSDoc block, backing `context` content extraction.
- `just context`: prints the linked counterpart content of the uncommitted
  changes.
- AI integration recipes under `docs/integrations/`: on-edit counterpart
  awareness and gate triage for Claude Code and Codex, and a CI recipe for
  gating the PR change set and reporting counterpart content.
- Copyable agent hook scripts under `examples/hooks/`: a `PostToolUse` hook
  that surfaces linked counterpart content on edit, and a `Stop` hook that
  reports `related --gate` findings with the flagged counterparts' content as
  Stop `additionalContext`.
- Distributable agent skills under `templates/skills/`: `speclink-annotate`
  (create `@doc`/`@code` link pairs and verify them with `speclink check`) and
  `speclink-sync` (triage `related --gate` findings using `speclink context`).
  Both are also installed in this repository's `.claude/skills/`.

### Changed

- Markdown section extraction moved from the LSP layer into `src/core/` and is
  now shared by LSP hover and `speclink context` (no behavior change).

## [0.2.0] - 2026-06-11

### Added

- `speclink related`: an informational command that lists the linked
  counterparts of a set of changed files (positional arguments or
  newline-separated stdin via `--stdin`), marking whether each counterpart is
  itself in the change set. Designed to sit behind `git diff --name-only` in
  pre-commit hooks and CI. Supports `--root` and `--json`; always exits `0` on
  success.
- `speclink related --gate`: a gate mode that reports only the counterparts
  that are not themselves in the change set and exits `1` when any exist. The
  check is symmetric (changed code with unchanged linked docs, and changed
  docs with unchanged linked code). Combines with `--json` for a
  machine-readable violations report.
- `speclink lsp`: a Language Server over stdio that exposes the SpecLink link
  graph to editors, with JSON-RPC `Content-Length` framing and the standard
  `initialize` / `initialized` / `shutdown` / `exit` lifecycle.
- `textDocument/publishDiagnostics`: the existing v0.1 diagnostics surfaced in
  the editor, refreshed on document changes with a short debounce.
- `textDocument/hover`: inline Markdown spec sections for linked code symbols,
  and the declaration signature line for linked headings.
- `textDocument/definition` and `textDocument/references` over the symmetric
  counterpart relation, including one-to-many navigation.
- Scanner range enrichment (`nameRange`, `headingTextRange`, `targetRange`) and
  a whole-project model with buffer overlay backing the language server.
- A minimal VS Code client extension under `editors/vscode/` to verify the
  server in a real editor.

## [0.1.0] - 2026-06-07

Initial release of the SpecLink CLI.

### Added

- `@doc` annotation parsing from TypeScript JSDoc via the TypeScript Compiler API.
- `@code` annotation parsing from Markdown HTML comments.
- Markdown scanner with v0.1 heading anchor generation.
- Configuration loading (`speclink.config.json`) with `*`/`**` glob scanning.
- Bidirectional link resolution between code and documentation.
- Deterministic, machine-readable diagnostics.
- `speclink check` command with `--root`, `--json`, and `--audit` options.
- `speclink --version` (alias `-v`) and `speclink --help` (alias `-h`).

[Unreleased]: https://github.com/salan70/docbolt/compare/v0.20.0...HEAD
[0.20.0]: https://github.com/salan70/docbolt/releases/tag/v0.20.0
[0.19.0]: https://github.com/salan70/docbridge/releases/tag/v0.19.0
[0.18.0]: https://github.com/salan70/docbridge/releases/tag/v0.18.0
[0.17.0]: https://github.com/salan70/docbridge/releases/tag/v0.17.0
[0.16.0]: https://github.com/salan70/docbridge/releases/tag/v0.16.0
[0.15.0]: https://github.com/salan70/docbridge/releases/tag/v0.15.0
[0.14.0]: https://github.com/salan70/docbridge/releases/tag/v0.14.0
[0.13.1]: https://github.com/salan70/docbridge/releases/tag/v0.13.1
[0.13.0]: https://github.com/salan70/docbridge/releases/tag/v0.13.0
[0.12.0]: https://github.com/salan70/docbridge/releases/tag/v0.12.0
[0.11.0]: https://github.com/salan70/docbridge/releases/tag/v0.11.0
[0.10.1]: https://github.com/salan70/docbridge/releases/tag/v0.10.1
[0.10.0]: https://github.com/salan70/docbridge/releases/tag/v0.10.0
[0.9.0]: https://github.com/salan70/docbridge/releases/tag/v0.9.0
[0.8.0]: https://github.com/salan70/docbridge/releases/tag/v0.8.0
[0.7.0]: https://github.com/salan70/docbridge/releases/tag/v0.7.0
[0.6.1]: https://github.com/salan70/docbridge/releases/tag/v0.6.1
[0.6.0]: https://github.com/salan70/docbridge/releases/tag/v0.6.0
[0.5.2]: https://github.com/salan70/docbridge/releases/tag/v0.5.2
[0.5.1]: https://github.com/salan70/docbridge/releases/tag/v0.5.1
[0.5.0]: https://github.com/salan70/docbridge/releases/tag/v0.5.0
[0.4.1]: https://github.com/salan70/docbridge/releases/tag/v0.4.1
[0.4.0]: https://github.com/salan70/docbridge/releases/tag/v0.4.0
[0.3.0]: https://github.com/salan70/docbridge/releases/tag/v0.3.0
[0.2.0]: https://github.com/salan70/docbridge/releases/tag/v0.2.0
[0.1.0]: https://github.com/salan70/docbridge/releases/tag/v0.1.0
