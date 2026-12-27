# Getting started

Kokoronome links Markdown sections to code files and checks that the links hold.
It cannot tell whether the text matches the code. You or a coding agent review that.

1. Run `kokoronome init`. Check the code paths, extensions, and documentation paths that it proposes. See [Configuration](configuration.md).
2. Add a link before a heading. See [Linking](linking.md).
3. Run `kokoronome validate` to check the links.
4. Run `kokoronome unlinked` to list what no link covers. See [Commands](commands.md).

To run the checks in CI or a hook, see [Automation](automation.md).
