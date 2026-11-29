# TODO

Done items are removed; the history is in `git log` and `CHANGELOG.md`.
One commit per item (two small related ones may share).

## Later

### Features
- [ ] Locale-aware month names (now always English `%b`).
- [ ] Entries whose metadata cannot be read (a `drw-` directory) are dropped; `ls` lists them as `?????????`. Needs `Entry.metadata` to become optional across columns, sorting, icons and filters: discuss first (architecture).
- [ ] Escape invisible Cf characters (U+200B, U+FEFF): look-alike names.
- [ ] Honour `COLUMNS` for the grid when piped with `one_per_line = false`.
- [ ] `--total-size`: mark partial totals (unreadable parts) in the listing.
- [ ] No hyperlinks for `TERM=linux`/`vt100`; hyperlinks for `elx ../x` keep `..` and have no hostname (matters over ssh).
- [ ] Hidden-entries footer may blame the wrong reason (`.elxignore` + gitignored counted under `-G`; anything unexplained under `-u`).
- [ ] Document that sorting is by code point (no locale collation, e.g. tr_TR).

### Code and build
- [ ] PKGBUILDs (`~/projects/elx-package/PKGBUILD`, `aur/PKGBUILD`) and `make install`: `"$bin" --man | install -Dm644 /dev/stdin ...` hides a failing generator: a pipeline's status is its last command's, and makepkg does not set pipefail, so an `elx --completions zsh` that fails or prints nothing still installs an empty file and the build passes. Generate the man page and completions into files with separate commands first (errexit then stops the build), then install them.
- [ ] A real benchmark setup (a script in `scripts/`, reproducible fixtures) and measurements across many scenarios (flat/deep/huge trees, git repo vs not, grid/long/tree, cold/warm cache, to a pipe and to a pty) against `ls`, `eza` and `lsd`.
- [ ] Compute only what the settings use (design first). Today a listing that dims or hides gitignored entries (the default) runs a full git status for the listed path, although it needs only "is this ignored", which the exclude rules plus the index answer (`mark_ignored_scopes` already does that for scope paths). Likewise `--changed` needs only changed entries, and the git column only the statuses of shown entries plus directory summaries. Goal: each git need maps to the cheapest query, checked against `git status` in tests (tracked files under ignore patterns, nested repos, submodules, ignored parents).
- [ ] Grid layout is O(entries × candidate columns), like GNU ls; the column bound uses the narrowest name, which only helps with long names. A one-pass layout (all column counts at once) if it ever matters.
- [ ] Font-directory scan for `icons = "auto"` runs on every tty invocation: unbounded with many fonts.
- [ ] Fewer allocations when formatting long/tree rows: ~10 µs of own time per line (`elx -Tla -u` on 223k entries: ~2.2 s user to /dev/null), from `format!`/`to_string` per cell and per painted span. Profile first (`perf`).
- [ ] Release profile: consider `lto = "thin"` (binary is ~10 MB, mostly gix).
