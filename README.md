# docbolt

![docbolt logo](docs/assets/docbolt-logo.svg)

docbolt links Markdown sections to the code files that implement them, and
checks that the links hold. Put a comment before a heading:

```markdown
<!-- @code src/auth.ts -->

## Login

Users sign in with email.
```

It is a single executable, works offline, and works with any language because it
does not parse code. It checks the links. Whether the text still matches the code
is for you or your coding agent to review.

## Install

- Download the executable for your platform from
  [GitHub Releases](https://github.com/salan70/docbolt/releases), make it
  executable, and put it on your `PATH`.
- Nix: `nix profile install github:salan70/docbolt`
- Rust 1.83 or later:
  `cargo install --locked --git https://github.com/salan70/docbolt docbolt`

You can [verify a download](docs/specs/contracts.md#release-integrity).

### Upgrade from an earlier name

docbolt was named DocBridge up to version 0.18.0 and Kokoronome in 0.19.0. It
does not read the file names of either, so change your project once. Your `@code`
lines stay as they are. In these steps, `<old>` is `docbridge` or `kokoronome`.

1. Rename `<old>.config.json` to `docbolt.config.json`.
2. Delete `.agents/skills/<old>/`, and `.claude/skills/<old>/` if you have it.
   Keep a copy of any edits you made there. Do not run `<old> deinit`, because it
   also removes your `@code` lines.
3. Run `docbolt init`, with `--claude` if you use `.claude/skills/`. It keeps
   your configuration and installs the renamed Skill.
4. Replace `<old>` with `docbolt` in CI, Git hooks, scripts, and agent
   instructions. If CI downloads a pinned release, also update its version and
   checksum. Then uninstall the old executable.

If you used the npm package `docbridge` (0.16.0 or earlier), first follow the
[migration guide](https://github.com/salan70/docbridge/blob/f6621133f1d49614a1ee4f350d07fd93c446984e/crates/docbridge/guides/migration.md)
with the 0.18.0 executable, and then these steps.

## Use

```sh
docbolt init                # propose a configuration
docbolt validate            # check the links
docbolt links src/auth.ts   # show the sections linked to a file
docbolt unlinked            # list code and sections without a link
docbolt docs                # read the guides for your version
```

## Contributing

See the [contributor guide](docs/contributing/README.md).
To tell us what went wrong or what is missing, see
[Report a problem or an idea](docs/contributing/README.md#report-a-problem-or-an-idea).
