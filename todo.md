# TODO

Done items are removed; the history is in `git log` and `CHANGELOG.md`.
One commit per item (two small related ones may share).

## Later

### Features
- [ ] Locale-aware month names (now always English `%b`).
- [ ] `--total-size`: mark partial totals (unreadable parts) in the listing.
- [ ] `-R`: report `cannot open directory` for listed subdirectories that cannot be read, like GNU `ls -R` (exit status is already 1).

### Code and build
- [ ] Benchmarks on the host itself (`scripts/bench run`, needs `hyperfine`) and with a cold cache (`run --cold`, needs sudo); only the container runs exist so far.
- [ ] Compute only what the settings use (design first: `Entry` gets lazy or partial metadata, a cross-cutting change). Nothing the output does not show is read or built.
  - git: Measured (`scripts/bench`, 45k-file repo): the default grid or `-l` of the 53-entry top level takes 150–220 ms, against 5 ms with `--no-git` and under 1 ms for ls/eza/lsd. Today a listing that dims or hides gitignored entries (the default) runs a full git status for the listed path, although it needs only "is this ignored", which the exclude rules plus the index answer (`mark_ignored_scopes` already does that for scope paths). Likewise `--changed` needs only changed entries, and the git column only the statuses of shown entries plus directory summaries. Goal: each git need maps to the cheapest query, checked against `git status` in tests (tracked files under ignore patterns, nested repos, submodules, ignored parents).
  - stat: a grid without color, icons, `-F`, size/time sort or filters needs only the name and the `readdir` type: no `lstat` at all (100k syscalls on 100k entries). Otherwise `statx` with only the fields in use, like GNU ls.
  - symlinks: `read_link` and the target check only for `-l`, `-F` and colors.
  - theme and icons: no theme building and no font scan when colors and icons are off.
  - paths: `abs_path`, `link_path` and `canonicalize` only when hyperlinks or git need them.
- [ ] Grid layout is O(entries × candidate columns), like GNU ls; the column bound uses the narrowest name, which only helps with long names. A one-pass layout (all column counts at once) if it ever matters.
- [ ] Font-directory scan for `icons = "auto"` runs on every tty invocation: unbounded with many fonts.
- [ ] Fewer allocations when formatting long/tree rows: ~10 µs of own time per line (`elx -Tla -u` on 223k entries: ~2.2 s user to /dev/null), from `format!`/`to_string` per cell and per painted span. Profile first (`perf`). Also per entry: the escaped name, the Unicode width and each painted span are built as `String`s; GNU ls writes C strings straight into one stdio buffer. Measured (`scripts/bench`): 1.2–2.4× GNU ls with equal features.
- [ ] Hidden-entries footer: measure the `.ignore`/`.elxignore` ancestor check on a big, deep tree with many hidden entries (cached per directory per thread, one lookup per ancestor per hidden entry).
- [ ] Memory: 110 MiB for a 100k-entry tree (`-T`) and 170 MiB for `-l` of 100k entries in one directory, against 3–29 MiB for GNU ls and 55–76 MiB for eza/lsd in the tree (hyperfine 2 peak RSS). Find what holds it (whole `Metadata` per entry, the rebuilt tree, formatted rows). GNU `ls -R` stays at 3 MiB because it prints a directory and forgets it; elx keeps the whole tree (two `PathBuf`s, two names and a full `Metadata` per entry) until it prints. A thinner `Entry`, and printing a directory at a time where the view allows (`-R`, `-1`).
- [ ] Walk strategy: on a warm cache the parallel walk costs more than it saves (tree of 100k entries: 844 ms CPU for 532 ms wall; GNU `ls -R` 230 ms). Walk sequentially for small trees or a single directory; check with `scripts/bench run --cold` where parallelism should pay.
- [ ] Release profile: consider `lto = "thin"` (binary is ~10 MB, mostly gix).
