# Automation

Use `docbridge validate` to check structural consistency in CI or a hook. It exits 0 on success and 1 on errors. Unlinked items are not errors, so inspect `docbridge unlinked` separately when coverage matters.

## Review unchanged sections

Run one of these commands from the project root with Git on your PATH.

```sh
docbridge review --staged
docbridge review --base origin/main --json --include-content
```

Use `--staged` before committing. It compares the index with `HEAD`, or with an empty tree before the first commit.
Use `--base` to compare the committed branch with its merge base with the named revision.
Fetch enough history to reach that commit. Both modes read the configuration and files from Git, so unstaged edits have no effect.

For an agent review, check `complete` and read any `diagnostics` first.
For each entry in `candidates`, compare the section's `content` with the diff for its `changed_code` paths.
For example, editing the Timeouts section leaves Quotas on the list if the upload code linked to Quotas changed.
Decide whether the behavior still matches the text. A candidate alone exits 0, so a hook can show these suggestions without blocking a commit.

## GitHub Actions

On a GitHub-hosted Ubuntu runner, use a pinned version and checksum:

```yaml
- name: Validate documentation links
  env:
    DOCBRIDGE_VERSION: 0.17.0
    DOCBRIDGE_SHA256: 6660b2da8004687529d96bc967a3b29bbd088e8de53e1b1b62c681ccf79af2aa
  run: |
    docbridge="$RUNNER_TEMP/docbridge"
    curl -fsSL -o "$docbridge" "https://github.com/salan70/docbridge/releases/download/v${DOCBRIDGE_VERSION}/docbridge-x86_64-unknown-linux-musl"
    echo "$DOCBRIDGE_SHA256  $docbridge" | sha256sum -c -
    chmod +x "$docbridge"
    "$docbridge" validate
```

Copy the checksum for `docbridge-x86_64-unknown-linux-musl` from the `SHA256SUMS` asset of the release that you pin. When another file pins the DocBridge version, such as a Nix flake, update that pin in the same change as `DOCBRIDGE_VERSION` and `DOCBRIDGE_SHA256`.

Use `docbridge links` to discover directly related files and sections for a human or AI semantic review. First inspect the relationships without content, then read the relevant files and sections or request `--include-content` for selected paths. That flag includes full, untruncated content. For structured consumers, `--json` returns nodes and edges. Handle partial success exit 2 and stderr warnings before treating the result as complete.

To review the files a branch changes, feed its diff into `links` and pass `--ignore-unmanaged` so entries outside the managed set do not make the result incomplete:

```sh
git -c core.quotePath=false diff --name-only --diff-filter=d origin/main...HEAD | docbridge links --stdin --ignore-unmanaged
```

Empty stdin selects nothing, rather than the whole project. Invalid section selectors, missing or unreadable managed files, and unsafe paths in the list are still reported, so an exit 2 keeps its partial-result meaning. A list made only of unmanaged entries exits 0 with an empty graph only when the project has no other diagnostics; project-wide diagnostics, such as a broken annotation elsewhere, still make the result incomplete. Git octal-escapes non-ASCII paths by default; `-c core.quotePath=false` keeps them literal so `links` can read them.

The old `related --gate` workflow is not part of vNext. Structural checks cannot decide whether code and documentation mean the same thing, so keep semantic review as an explicit separate step. With `--json`, warnings and errors go to stderr and stdout stays valid JSON.
