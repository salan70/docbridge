# Removal

1. Run `kokoronome deinit --dry-run` to see what will be removed.
2. Run `kokoronome deinit` in a terminal and confirm. There is no option to skip the confirmation.
3. Remove the references listed under `Manual reference cleanup:` yourself, such as CI steps and Git hooks.
4. Uninstall the executable with the method that installed it: delete the file, `nix profile remove`, `cargo uninstall kokoronome`, or your declarative Nix configuration.

`deinit` removes the configuration, `@code` lines, and Skill files that Kokoronome installed and you did not edit. It keeps edited Skill files, `@code` examples in code blocks, and malformed `@code` lines, so check those by hand.

If any file changes after you see the plan, `deinit` writes nothing. If it stops partway, it lists what changed. Run it again to finish.
