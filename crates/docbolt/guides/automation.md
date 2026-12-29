# Automation

Run `docbolt validate` in CI or a Git hook. It exits 1 if a link is broken.

## GitHub Actions

This step installs a pinned release on a Linux x64 runner and checks its checksum:

```yaml
- name: Validate documentation links
  env:
    DOCBOLT_VERSION: 0.20.0
    DOCBOLT_SHA256: "<checksum>"
  run: |
    docbolt="$RUNNER_TEMP/docbolt"
    curl -fsSL -o "$docbolt" "https://github.com/salan70/docbolt/releases/download/v${DOCBOLT_VERSION}/docbolt-x86_64-unknown-linux-musl"
    echo "$DOCBOLT_SHA256  $docbolt" | sha256sum -c -
    chmod +x "$docbolt"
    "$docbolt" validate
```

Set the version that you want, and copy the checksum of `docbolt-x86_64-unknown-linux-musl` from the `SHA256SUMS` file of that release.

## Find text that a code change may have outdated

`review` lists sections that link to changed code but did not change themselves. It needs Git.

```sh
docbolt review --staged
docbolt review --base origin/main --json --include-content
```

- `--staged` compares the index with `HEAD`. Use it before a commit.
- `--base` compares `HEAD` with its merge base with the revision. Fetch enough history to reach that commit.

Compare each listed section with the diff of its `changed_code` files, and update the text if it is wrong. A listed section does not fail the command.

## Find everything linked to a branch's changes

```sh
git -c core.quotePath=false diff --name-only --diff-filter=d origin/main...HEAD | docbolt links --stdin --ignore-unmanaged
```

`core.quotePath=false` keeps non-ASCII paths readable. A nonzero exit code means that the list is incomplete.
