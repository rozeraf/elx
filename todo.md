# TODO

Done items are removed; the history is in `git log` and `CHANGELOG.md`.
One commit per item (two small related ones may share).

## Later

### Features
- [ ] Locale-aware month names (now always English `%b`).
- [ ] `--total-size`: mark partial totals (unreadable parts) in the listing.
- [ ] Experimental: hidden-entries footer under post-filters. Today it counts what the walk hid before `--only` and the other post-filters run, so `elx -T --only '*.md'` says `5 dotfiles (-a)` and `-a` then shows one (`.gitignore` does not match, `.git` holds no match). Try: hidden files go through the post-filters before they are counted (a name match; `lstat` only for size/time bounds; under 1 ms); hidden directories are not searched (walking them costs as much as showing them, ~5 µs per entry, 0.1–1 s for `.git`/`node_modules`/`target`) and get their own reason, e.g. `2 dirs not searched (-a)`. Keep it only if the footer stays cheap and reads better; SPEC §5 ("Entries removed by post-filters are not counted") changes with it.
- [ ] `-R`: report `cannot open directory` for listed subdirectories that cannot be read, like GNU `ls -R` (exit status is already 1).

### Code and build
- [ ] Benchmarks: a cold-cache run (`scripts/bench run --cold`, needs sudo). Add `plain` scenarios (`ls -1`/`-C`/`-l` against `elx --no-color --no-icons --no-git` with the same flags): the main metric for the items below; the target is 1.0–1.2× GNU ls.
- [ ] Compute only what the settings use (design first: `Entry` gets lazy or partial metadata, a cross-cutting change). Nothing the output does not show is read or built.
  - git: Measured (`scripts/bench`, 45k-file repo): the default grid or `-l` of the 53-entry top level takes 45–55 ms on the host (150–220 ms in containers, where the index stat data does not match and every file is re-read), against 5 ms with `--no-git` and 1–3 ms for GNU ls. Today a listing that dims or hides gitignored entries (the default) runs a full git status for the listed path, although it needs only "is this ignored", which the exclude rules plus the index answer (`mark_ignored_scopes` already does that for scope paths). Likewise `--changed` needs only changed entries, and the git column only the statuses of shown entries plus directory summaries. Goal: each git need maps to the cheapest query, checked against `git status` in tests (tracked files under ignore patterns, nested repos, submodules, ignored parents).
  - stat: a grid without color, icons, `-F`, size/time sort or filters needs only the name and the `readdir` type: no `lstat` at all (100k syscalls on 100k entries). Otherwise `statx` with only the fields in use, like GNU ls.
  - symlinks: `read_link` and the target check only for `-l`, `-F` and colors.
  - theme and icons: no theme building when colors are off, no font scan when icons are off. With `icons = "auto"` on a tty the scan runs on every invocation (3–6 ms on the host with Nerd Fonts installed, `scripts/bench` pty rows) and is unbounded with many fonts: cache its answer or bound it.
  - paths: `abs_path`, `link_path` and `canonicalize` only when hyperlinks or git need them.
- [ ] Grid layout is O(entries × candidate columns), like GNU ls; the column bound uses the narrowest name, which only helps with long names. A one-pass layout (all column counts at once) if it ever matters.
- [ ] Fewer allocations when formatting long/tree rows: ~10 µs of own time per line (`elx -Tla -u` on 223k entries: ~2.2 s user to /dev/null), from `format!`/`to_string` per cell and per painted span. Profile first (`perf`). Also per entry: the escaped name, the Unicode width and each painted span are built as `String`s; GNU ls writes C strings straight into one stdio buffer. Measured (`scripts/bench`): 1.2–2.4× GNU ls with equal features.
- [ ] Hidden-entries footer: measure the `.ignore`/`.elxignore` ancestor check on a big, deep tree with many hidden entries (cached per directory per thread, one lookup per ancestor per hidden entry).
- [ ] Memory: 110 MiB for a 100k-entry tree (`-T`) and 170 MiB for `-l` of 100k entries in one directory, against 3–29 MiB for GNU ls and 55–76 MiB for eza/lsd in the tree (hyperfine 2 peak RSS). Find what holds it (whole `Metadata` per entry, the rebuilt tree, formatted rows). GNU `ls -R` stays at 3 MiB because it prints a directory and forgets it; elx keeps the whole tree (two `PathBuf`s, two names and a full `Metadata` per entry) until it prints. A thinner `Entry`, and printing a directory at a time where the view allows (`-R`, `-1`).
- [ ] Walk strategy: on a warm cache the parallel walk costs more than it saves (tree of 100k entries: 844 ms CPU for 532 ms wall; GNU `ls -R` 230 ms). Walk sequentially for small trees or a single directory; check with `scripts/bench run --cold` where parallelism should pay.
- [ ] Startup and binary size: ~2 ms over GNU ls on small directories (`scripts/bench`: `-l` of 53 entries, 5.6 ms vs 3.8 ms). Candidates: release profile `lto = "thin"` (binary is ~10 MB, mostly gix), no gix initialisation when git is not needed, a cheaper path when there is no config file. Measure each.
