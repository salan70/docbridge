# Commands

Run commands from the project root, or pass `--root` where it is listed. Kokoronome does not search parent directories for the configuration.

| Command    | Purpose                                             | Options                                                                                |
| ---------- | --------------------------------------------------- | -------------------------------------------------------------------------------------- |
| `validate` | Check the configuration and every link              | `--json`, `--root <directory>`                                                         |
| `links`    | Show the code and sections linked to a selection    | `--json`, `--root`, `--stdin`, `--include-content`, `--sections`, `--ignore-unmanaged` |
| `unlinked` | List code files and sections that no link covers    | `--json`, `--root`, `--stdin`, `--ignore-unmanaged`                                    |
| `review`   | List unchanged sections linked to changed code      | `--staged` or `--base <revision>`, `--json`, `--root`, `--include-content`             |
| `init`     | Propose a configuration and install the Skill       | `--root`, `--dry-run`, `--yes`, `--force`, `--claude`                                  |
| `deinit`   | Remove what Kokoronome added to the project         | `--dry-run`                                                                            |
| `docs`     | Print these guides with `list` or `show <name>`     |                                                                                        |
| `help`     | Print the command list, or the usage of one command |                                                                                        |

More about [`review`](automation.md), [`init`](configuration.md), and [`deinit`](deinit.md).

## Selectors

`links` and `unlinked` cover the whole project unless you select files, directories, globs, or [section IDs](linking.md). Pass them as arguments, or one per line with `--stdin`. Empty stdin selects nothing.

- A directory selects the managed files below it. Its name is not read as a glob.
- An absolute path works if it is inside the root.
- A section ID that does not exist is an error that lists similar IDs.
- `--ignore-unmanaged` skips paths that the configuration does not include. It still reports missing files and sections.

`links` follows direct links only. `--include-content` adds the full text of each file and section. `--sections` lists section IDs instead of links.

In `unlinked`, a linked section also covers its child sections. If you select only a section, the text before the first heading is left out.

## Exit codes

| Code | Meaning                                                                                    |
| ---- | ------------------------------------------------------------------------------------------ |
| 0    | Success. Unlinked items, review candidates, and a glob that matches nothing are not errors |
| 1    | An error, or an incomplete scan                                                            |
| 2    | `links` only: some results are usable, but there were errors                               |
| 3    | Invalid arguments, or an unknown guide                                                     |

Errors go to stderr, so `--json` output on stdout stays valid. If `complete` is `false` in the JSON, the result is missing something.
