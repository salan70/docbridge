# Linking

Put a `@code` comment before a heading to link that section to a code file:

```markdown
<!-- @code src/example.ts -->

## Example

Describe the behavior here.
```

- Use a heading that starts with `#` through `######`. Underlined headings are not supported.
- Only blank lines and other `@code` lines may stand between the comment and its heading.
- A section can link to several files, and several sections can link to one file.
- A link names a whole file, not a symbol in it. The file must be in the [configured code](configuration.md).
- Repeating a link on one heading is an error.
- Comments and headings inside fenced code, HTML comments, `<pre>`, `<script>`, `<style>`, and `<textarea>` are ignored. An HTML comment hides later lines only if `<!--` starts its line.

A section runs to the next heading of the same or a higher level, so it includes its child sections.

## Section IDs

Commands name a section by its file and full heading path, such as `docs/guide.md#parent/child`. To list the IDs of a file, run `kokoronome links --sections <file>`.

Each part is the heading in lowercase, with every run of characters other than letters, numbers, and `_` replaced by `-`. Hyphens at the ends are removed, and a heading with nothing left becomes `section`. Repeated sibling headings get `-2`, `-3`, and so on.
