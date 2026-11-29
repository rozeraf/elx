# TODO

Done items are removed; the history is in `git log` and `CHANGELOG.md`.
One commit per item (two small related ones may share).

## Before 0.4.0 (pre-release audit)

In this order; every fix with a regression test where it makes sense.

### Security
- [ ] Listing a repo runs `filter.<driver>.process/clean/smudge` from its `.git/config` through gix status (git.rs `repo.status()`); an unpacked tarball with `.git` can run code via `ls`. Never run filter drivers (nor fsmonitor); a status error must not be swallowed silently.
- [ ] Unescaped paths on stderr: `cannot access`, `cannot open directory`, walker errors, the `--changed` warning (main.rs, walker.rs). Route every path in a message through `escape_terminal_os`.
- [ ] Theme icon glyphs are printed raw (`[theme.icons] dir = "\u001b]0;x\u0007"`): reject control and bidi characters.
- [ ] Owner/group names are printed unescaped and measured in bytes (`len()`): escape them and use display width.

### Bugs
- [ ] Repeated flags are a clap error (`elx -ll`, `-1 -1`, `-tt`; breaks `alias ls='elx -l'` + `ls -l`): `args_override_self`.
- [ ] `-t`/`-S` order ties Z→A: the implied reverse also flips the name tie-break; SPEC §7 says only `-r` does.
- [ ] `--total-size` is quadratic in the number of top-level directories (nested-root check, `roots.iter().any` per directory).
- [ ] `--total-size` counts a bind mount of the same file system twice (mountinfo is checked only on a device change), and drops walk errors silently (deep trees → 0, exit 0).
- [ ] Size rounding: 1048575 B shows `1024.0 K` instead of `1.0 M`.
- [ ] `-lR` builds a new `ColumnFormatter` (and passwd cache) per section: 3× slower than `-lT`.
- [ ] Walk errors without a path (`elx -R /` → `elx: Input/output error`).
- [ ] Entries whose metadata cannot be read are dropped (`drw-` directory): list them with unknown metadata, like `ls` (`?????????`).
- [ ] Devices show `0 B`: show `major, minor` from `st_rdev`.
- [ ] `[long] columns = []` prints blank lines.
- [ ] `--init-config` follows a dangling `config.toml` symlink and its errors name no path: `create_new` + context.
- [ ] Trailing blanks in the `-lT` header.
- [ ] Grid layout cost grows with terminal width × entries: start from `width / (min width + 2)` columns.

### CI and packaging
- [ ] `make dist` tarball is not reproducible (member mtimes, gzip header): `--mtime` from the last commit, `gzip -n`.
- [ ] Run `make dist` in CI (it would first run on the v0.4.0 tag).
- [ ] Actions on Node 20 (`checkout@v4`, `action-gh-release@v2`): update; pin third-party actions by SHA in release.yml; Dependabot for actions.
- [ ] release.yml grants `contents: write` to every step: read-only build job, separate release job.
- [ ] Makefile: `build:` does not refresh `$(BIN)`; `CARGO_TARGET_DIR` ignored.
- [ ] AUR PKGBUILD: `options=('!debug')` (empty `elx-debug`); personal PKGBUILD: `cargo fetch --target`, `checkdepends=(git)`, no `if` around LICENSE.
- [ ] cliff.toml: skip CLAUDE.md/todo.md docs commits; a Breaking group.

### Tests
- [ ] Host `ELX_*` leaks into some integration tests (filtering.rs `run`, broken_pipe, theme, print_config): one helper with `env_clear()`.
- [ ] `TMPDIR` inside a gitignored path breaks theme tests (names dimmed): `--git-ignore=show` there; walker test `git init` without clearing `GIT_*`.
- [ ] Missing tests: `-R` format, `-t`/`-S` ties, stderr escaping, glyph sanitising, filter-driver safety, wide/ZWJ names in the grid, `--total-size` nested operands and hard links across roots, symlink-to-directory operands.

### Docs and comments
- [ ] SPEC §3.2: a paragraph inside the table breaks the `-F`/`-o`/`--bytes`/`--total-size` rows.
- [ ] Undocumented: `ELX_IGNORE` needs list syntax (`'["*.log"]'`); staged renames show `M`; `elx -l link-to-dir` lists the contents; release binary needs glibc ≥ 2.34; `--print-config` does not show `[long]` columns/headers or per-type hyperlinks.
- [ ] Man page: FILES and ENVIRONMENT sections (config path, `ELX_*`, `NO_COLOR`, `LS_COLORS`, `TERM`).
- [ ] The release tarball's README links to files it does not contain.
- [ ] Config error messages leak Rust type names (`untagged enum WhenValue`, `struct LongConfig`).
- [ ] Comments: config.rs "ties keep filesystem order" (wrong), template "Colors (and later icons)", template `[all] (-a)` (also `-A`/`-u`), misplaced main.rs "ls -R names every directory"; missing *why* at size.rs empty-parent filter and walker.rs `.git` exists check.
- [ ] Small code cleanups: `SortOptions` duplicates `SortConfig`; `LongView`/`TreeView` take 6 arguments (columns/headers/autohide belong in `DisplayOptions`); `Local::now()` per date cell; `format!` per byte in `file_uri`; `use clap::Parser` after a function; grid tests named `test_*`.

## Later

### Features
- [ ] Locale-aware month names (now always English `%b`).

- [ ] Escape invisible Cf characters (U+200B, U+FEFF): look-alike names.
- [ ] Honour `COLUMNS` for the grid when piped with `one_per_line = false`.
- [ ] `--total-size`: mark partial totals (unreadable parts) in the listing.
- [ ] No hyperlinks for `TERM=linux`/`vt100`; hyperlinks for `elx ../x` keep `..` and have no hostname (matters over ssh).
- [ ] Hidden-entries footer may blame the wrong reason (`.elxignore` + gitignored counted under `-G`; anything unexplained under `-u`).
- [ ] `--print-theme` writes style texts unescaped (use `toml_string`).
- [ ] Document that sorting is by code point (no locale collation, e.g. tr_TR).

### Code and build
- [ ] Font-directory scan for `icons = "auto"` runs on every tty invocation: unbounded with many fonts.
- [ ] Fewer allocations when formatting long/tree rows: ~10 µs of own time per line (`elx -Tla -u` on 223k entries: ~2.2 s user to /dev/null), from `format!`/`to_string` per cell and per painted span. Profile first (`perf`).
- [ ] Release profile: consider `lto = "thin"` (binary is ~10 MB, mostly gix).
- [ ] AUR `elx-bin`: PKGBUILD installing the release asset `elx-X.Y.Z-x86_64-unknown-linux-gnu.tar.gz` (checksum from its `.b2` asset), `provides=(elx)`, `conflicts=(elx)`; after the first release that has the asset (0.4.0).
