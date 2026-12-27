# Automation

Run `docbridge validate` in CI or a Git hook. It exits 1 if a link is broken.

## GitHub Actions

This step installs a pinned release on a Linux x64 runner and checks its checksum:

```yaml
- name: Validate documentation links
  env:
    DOCBRIDGE_VERSION: 0.18.0
    DOCBRIDGE_SHA256: 8d83ecd61bfa5d71ad4624d623ac74fdb52876cb0776336ec2fa0ab817423ae9
  run: |
    docbridge="$RUNNER_TEMP/docbridge"
    curl -fsSL -o "$docbridge" "https://github.com/salan70/docbridge/releases/download/v${DOCBRIDGE_VERSION}/docbridge-x86_64-unknown-linux-musl"
    echo "$DOCBRIDGE_SHA256  $docbridge" | sha256sum -c -
    chmod +x "$docbridge"
    "$docbridge" validate
```

To use another release, copy its checksum from the `SHA256SUMS` file of that release.

## Find text that a code change may have outdated

`review` lists sections that link to changed code but did not change themselves. It needs Git.

```sh
docbridge review --staged
docbridge review --base origin/main --json --include-content
```

- `--staged` compares the index with `HEAD`. Use it before a commit.
- `--base` compares `HEAD` with its merge base with the revision. Fetch enough history to reach that commit.

Compare each listed section with the diff of its `changed_code` files, and update the text if it is wrong. A listed section does not fail the command.

## Find everything linked to a branch's changes

```sh
git -c core.quotePath=false diff --name-only --diff-filter=d origin/main...HEAD | docbridge links --stdin --ignore-unmanaged
```

`core.quotePath=false` keeps non-ASCII paths readable. A nonzero exit code means that the list is incomplete.
