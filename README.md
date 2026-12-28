# DocBridge

DocBridge links Markdown sections to the code files that implement them, and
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
  [GitHub Releases](https://github.com/salan70/docbridge/releases), make it
  executable, and put it on your `PATH`.
- Nix: `nix profile install github:salan70/docbridge`
- Rust 1.83 or later:
  `cargo install --locked --git https://github.com/salan70/docbridge docbridge`

You can [verify a download](docs/specs/contracts.md#release-integrity).

### Upgrade from Kokoronome

DocBridge was named Kokoronome in version 0.19.0 only. It does not read the
Kokoronome file names, so change your project once. Your `@code` lines stay as
they are. If you come from 0.17.0 or 0.18.0, you have nothing to rename.

1. Rename `kokoronome.config.json` to `docbridge.config.json`.
2. Delete `.agents/skills/kokoronome/`, and `.claude/skills/kokoronome/` if you
   have it. Keep a copy of any edits you made there. Do not run
   `kokoronome deinit`, because it also removes your `@code` lines.
3. Run `docbridge init`, with `--claude` if you use `.claude/skills/`. It keeps
   your configuration and installs the renamed Skill.
4. Replace `kokoronome` with `docbridge` in CI, Git hooks, scripts, and agent
   instructions, and uninstall the old executable.

If you used the npm package `docbridge` (0.16.0 or earlier), first follow the
[migration guide](https://github.com/salan70/docbridge/blob/f6621133f1d49614a1ee4f350d07fd93c446984e/crates/docbridge/guides/migration.md).

## Use

```sh
docbridge init                # propose a configuration
docbridge validate            # check the links
docbridge links src/auth.ts   # show the sections linked to a file
docbridge unlinked            # list code and sections without a link
docbridge docs                # read the guides for your version
```

## Contributing

See the [contributor guide](docs/contributing/README.md).
To tell us what went wrong or what is missing, see
[Report a problem or an idea](docs/contributing/README.md#report-a-problem-or-an-idea).
