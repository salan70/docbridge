# Kokoronome

Kokoronome links Markdown sections to the code files that implement them, and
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
  [GitHub Releases](https://github.com/salan70/kokoronome/releases), make it
  executable, and put it on your `PATH`.
- Nix: `nix profile install github:salan70/kokoronome`
- Rust 1.83 or later:
  `cargo install --locked --git https://github.com/salan70/kokoronome kokoronome`

You can [verify a download](docs/specs/contracts.md#release-integrity).

### Upgrade from DocBridge

Kokoronome was named DocBridge up to version 0.18.0. It does not read the old
file names, so change your project once. Your `@code` lines stay as they are.

1. Rename `docbridge.config.json` to `kokoronome.config.json`.
2. Delete `.agents/skills/docbridge/`, and `.claude/skills/docbridge/` if you
   have it. Keep a copy of any edits you made there. Do not run `docbridge deinit`, because it also removes your `@code`
   lines.
3. Run `kokoronome init`, with `--claude` if you use `.claude/skills/`. It keeps
   your configuration and installs the renamed Skill.
4. Replace `docbridge` with `kokoronome` in CI, Git hooks, scripts, and agent
   instructions, and uninstall the old executable.

If you used the npm package `docbridge` (0.16.0 or earlier), first follow the
[migration guide](https://github.com/salan70/kokoronome/blob/f6621133f1d49614a1ee4f350d07fd93c446984e/crates/docbridge/guides/migration.md).

## Use

```sh
kokoronome init                # propose a configuration
kokoronome validate            # check the links
kokoronome links src/auth.ts   # show the sections linked to a file
kokoronome unlinked            # list code and sections without a link
kokoronome docs                # read the guides for your version
```

## Contributing

See the [contributor guide](docs/contributing/README.md).
To tell us what went wrong or what is missing, see
[Report a problem or an idea](docs/contributing/README.md#report-a-problem-or-an-idea).
