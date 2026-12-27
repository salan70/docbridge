# Automation

Run `kokoronome validate` in CI or a Git hook. It exits 1 if a link is broken.

## GitHub Actions

This step installs a pinned release on a Linux x64 runner and checks its checksum:

```yaml
- name: Validate documentation links
  env:
    KOKORONOME_VERSION: 0.19.0
    KOKORONOME_SHA256: "<checksum>"
  run: |
    kokoronome="$RUNNER_TEMP/kokoronome"
    curl -fsSL -o "$kokoronome" "https://github.com/salan70/kokoronome/releases/download/v${KOKORONOME_VERSION}/kokoronome-x86_64-unknown-linux-musl"
    echo "$KOKORONOME_SHA256  $kokoronome" | sha256sum -c -
    chmod +x "$kokoronome"
    "$kokoronome" validate
```

Set the version that you want, and copy the checksum of `kokoronome-x86_64-unknown-linux-musl` from the `SHA256SUMS` file of that release.

## Find text that a code change may have outdated

`review` lists sections that link to changed code but did not change themselves. It needs Git.

```sh
kokoronome review --staged
kokoronome review --base origin/main --json --include-content
```

- `--staged` compares the index with `HEAD`. Use it before a commit.
- `--base` compares `HEAD` with its merge base with the revision. Fetch enough history to reach that commit.

Compare each listed section with the diff of its `changed_code` files, and update the text if it is wrong. A listed section does not fail the command.

## Find everything linked to a branch's changes

```sh
git -c core.quotePath=false diff --name-only --diff-filter=d origin/main...HEAD | kokoronome links --stdin --ignore-unmanaged
```

`core.quotePath=false` keeps non-ASCII paths readable. A nonzero exit code means that the list is incomplete.
