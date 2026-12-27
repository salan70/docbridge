# Configuration

Kokoronome reads `kokoronome.config.json` in the project root.

```json
{
  "include": {
    "code": {
      "paths": ["src", "packages/*/src"],
      "extensions": [".ts", ".tsx", ".js"]
    },
    "docs": ["docs", "README.md"]
  },
  "exclude": { "code": ["**/*.test.ts", "**/*.d.ts"] }
}
```

- `include.code.paths` and `include.docs` name directories, which are searched recursively, or single files.
- `include.code.extensions` applies to every code path and is case-sensitive. To leave out some files with a listed extension, add them to `exclude.code`.
- Documentation files end in `.md`.
- In a glob, `*` matches within one path segment and `**` matches across segments.
- `exclude` wins over `include`. An empty list selects nothing. An unknown key is an error.
- Paths are relative to the root and use `/`. Absolute paths, `..`, backslashes, and `#` are rejected. Use `.` for the root itself.
- Kokoronome does not follow symlinks when it scans code and documentation. A symlink inside an included path is an error, and so is a selected file that is unreadable or not UTF-8 text.

## What init writes

`kokoronome init` proposes a configuration from the files it finds and installs an agent Skill in `.agents/skills/kokoronome/`. With `--claude`, it also installs `.claude/skills/kokoronome/`. Without a terminal, it writes only with `--yes`.

`init` never overwrites an existing configuration. It lists common source extensions only, and prints the other extensions it skipped so that you can add them.

`--force` replaces the Skill files that Kokoronome installed, including your edits to them. The Skill directory and its files must not be symlinks. A parent directory may be a symlink if it stays inside the project, such as `.agents/skills -> ../.claude/skills`.
