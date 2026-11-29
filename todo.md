# TODO

## 0.4.0: ready for other users (in progress)

Order = order of work. One commit per item (two small related ones may share).

### Blockers
- [x] `-l` is ~25x slower than `ls -l` on 20k files: owner/group looked up per file. Replace the abandoned `users` crate with `uzers` and its cache.
- [x] `-h` prints help, so `ls -lh` through an alias breaks. Keep help on `--help`, accept `-h` as a no-op (sizes are already human-readable).
- [x] Regular files are bright white (`theme/colors.rs`), invisible on light themes: use the terminal's default color.
- [x] Drop "personal" from Cargo.toml description, clap `about`, SPEC.md.

### Config and terminal
- [x] Robust config: unknown keys warn and are skipped (`serde_ignored`), a key with a bad value is dropped with an error, the rest still applies. Env: `ELX_LONG__HEADERS` style nested keys (`split("__")`), unknown `ELX_*` vars ignored silently.
- [x] `--color`, `--icons`, `--hyperlinks` take `auto|always|never`; `auto` honours TTY, `NO_COLOR`, `TERM=dumb`. Keep `--no-*`.
- [x] `icons = "auto"` by default: on when a Nerd Font is installed (file names with `NerdFont` in the fontconfig font dirs).
- [x] Defaults: `git_ignore = "dim"`; `collapse` by default for dependency/build/VCS dirs: `.git`, `node_modules`, `target`, `.venv`, `venv`, `__pycache__`, `.mypy_cache`, `.pytest_cache`, `.ruff_cache`, `.tox`, `.gradle`, `.next`, `.nuxt`, `.svelte-kit`, `.terraform`, `.zig-cache`, `zig-cache`, `.direnv`. Hyperlinks stay on.

### Flags (feat)
- [x] `-A` (dotfiles, like `-a`).
- [x] `-d`: list directories themselves, not their contents (`elx -d */`).
- [x] `-R`: recursive listing, one `path:` section per directory like `ls -R` (unlike `-T`).
- [x] README: say plainly that `alias ls=elx` is not 1:1 (`-u`, `-L`, `-G` differ on purpose).

### Performance (no asymptotic win possible: listing is Θ(n), sorting already O(n log n); cut per-file work)
- [x] Git status lookup canonicalizes the parent dir for every entry: do it once per directory.
- [x] Case-insensitive sort lowercases names on every comparison: compute keys once (`sort_by_cached_key` or precomputed keys).
- [x] Hidden summary reads every directory a second time: kept as a separate pass (folding it into the walk would mean re-implementing `.ignore` handling), but it now runs on several threads.
- [x] Absolute path computed per entry (`std::path::absolute` → `getcwd`, `fs/entry.rs:30`): compute once per directory and join names. Same place as the canonicalize item.
- [x] `status_for_path` walks all ancestors of every entry without a status (`git.rs:34`): pass an "inside ignored dir" flag down per directory, keep a single `get` per entry.
- [x] Unbuffered output (one `write` per line): `BufWriter` over `stdout().lock()`, flush before `process::exit` and before writing to stderr.
- [x] `-T -l` formats every cell twice (width pass + print pass, `display/tree.rs:148-185`), so owner/group are looked up twice: collect cells once, like the long view.
- [x] `matchers.ignore.clone()` deep-copies the `GlobSet` per directory (`fs/walker.rs:165`): `Arc<Gitignore>`.
- [x] `HashMap<Column, Cell>` per row in long view, `HashMap` widths in tree: `Vec` indexed by active column.
- [x] Name rendering duplicated between grid (`main.rs`) and `Column::Name` (`formatter.rs`); symlink target escaped twice: one `name_cell(entry, show_target)`.
- [x] Small per-entry allocations: permission string (10 `String`s), icons (two `to_lowercase` + clone), `colors.rs` `to_string`, `entry.rs` double `to_string_lossy().to_string()`, grid `display_name.clone()`; `-X` allocates the extension on every comparison.
- [x] Repository opened twice per run (`gix::discover` + `ThreadSafeRepository::open`): return the repo from `find_repo`.
- [x] Parallel walk (`ignore::WalkParallel`), last in this section. Measured on a bare walk (4 cores, SSD): warm cache ×1.8–11, cold cache ×3.2–5.4 vs the current per-level walk; a single sequential builder only helps on warm cache. Needs: tree rebuilt from the unordered stream, collapse/depth via `filter_entry`/`max_depth`, hidden counting per directory, nested-repo statuses computed lazily.
- [x] Measure before/after with the fixtures in `.scratch/perf/` (30k flat, 51k deep tree, repo with ignored `target/`).

### Polish
- [x] Cargo.toml: `rust-version = "1.88"`, `keywords`, `categories`.
- [x] Error messages like ls (`cannot open directory 'x': Permission denied`), no repeated path.
- [x] Docs: README rewrite (what/why, screenshot rendered via HTML with a `$` prompt line, install: AUR/cargo/source, quick start, config, differences from ls); man page via `clap_mangen`; `--completions` visible; Makefile `PREFIX`/`DESTDIR` + man/completions install; SPEC version.
- [x] `.gitattributes`: `export-ignore` for `CLAUDE.md`, `todo.md`. Remove `filtering-ux.md` (implemented; leftovers moved here).
- [x] Bug review by a subagent over the whole 0.4.0 diff, fix findings.

## Later

- [x] Custom icon/color themes via config (`[theme]`; now hardcoded in `src/theme/`, only 11 icon mappings, one icon for all dirs).
- [ ] `LS_COLORS` as an opt-in theme layer (`[theme] ls_colors = true`, off by default so dircolors users see no change): map `di ln ex pi so bd cd or` and `*.ext` to roles, ignore the rest (`ow tw su sg ca ...`); needs an SGR parser (`01;38;5;208`, `38;2;r;g;b`).
- [ ] User guide to the config as a `.md` document (after the theme work): how to read, write and debug a config without reading SPEC — layers and precedence, mode sections, filters and profiles, env vars, `--print-config`; themes: theme files, `--theme`/`--no-theme`, style syntax, roles, icons, `--print-theme` as a starting point. Worked examples.
- [ ] Directory size (du-style) in long view, opt-in (`--total-size`), since it walks the whole subtree.
- [x] More keys in mode sections: `depth`, `hyperlinks`, the rest of `sort.*`.
- [x] Named filter profiles (`--filter rust`).
- [x] Size/date filters (`--newer 2d`, `--larger 1M`).
- [ ] Non-UTF-8 names are shown lossily (`bad�name`); escape them like ls (`'bad'$'\377''name'`).
- [ ] Linux only: say so plainly or remove the fake `cfg(unix)` guards (unix traits are imported unconditionally anyway).
- [ ] CI: tests on push/PR; prebuilt binaries for an `elx-bin` AUR package.
- [ ] Locale-aware month names (now always English `%b`).
- [ ] Exact byte sizes in `-l` (option).
- [ ] Release profile: consider `lto = "thin"` (binary is ~10 MB, mostly gix).
- [ ] Fewer allocations when formatting long/tree rows: ~10 µs of own time per line (`elx -Tla -u` on 223k entries: ~2.2 s user to /dev/null), from `format!`/`to_string` per cell and per painted span. Profile first (`perf`).
