# elx specification

This document describes the behaviour of the current code; where it disagrees with
README.md or the config template, the code (and this file) is what actually happens.

## 1. Scope

elx is an `ls` replacement for Linux with three views (grid, long, tree), git status,
gitignore-aware filtering and a layered TOML config.

- Platform: Linux only. Icons assume a Nerd Font.
- Priorities: correctness first, performance second.
- Behaviour references: GNU coreutils `ls`, eza, lsd.

## 2. Invocation

```
elx [OPTIONS] [PATH]...
```

`PATH` defaults to `.`. Several paths can be given (`elx *.toml`, `elx src tests`); like `ls`:

- Missing path (and not a dangling symlink): `elx: cannot access '<path>': No such file or directory`
  on stderr; the other paths are still listed and the exit status is 1.
- File operands (anything that is not a directory) are shown first, as one list in the selected
  view, sorted with the normal sort options and printed with the path as given (`src/main.rs`),
  with their git status. The post-filters (section 5.5) do not apply to them.
- A symlink operand to a directory lists that directory, except with `-l`, `-F` or `-d`, where the
  link itself is shown (like `ls`); a tree (`-T`) always follows it.
- Then each directory operand, sorted the same way, by the path as given (`elx z/a b` lists `b`
  first). An empty operand (`elx ''`) is reported as missing. With more than one operand, each directory
  listing is preceded by a `<path>:` line and separated by a blank line. In tree view each
  directory gets its own tree.
- The hidden-entries footer (section 5.6) is printed once, with counts summed over all directories.

### 2.1 Exit status

| Code | Meaning |
|---|---|
| 0 | Success. |
| 1 | A path not found, invalid config generation, or at least one entry/directory could not be read. These are reported on stderr like `ls` does (`elx: cannot open directory 'x': Permission denied`, `elx: cannot access 'x': ...`) and the rest of the listing is still printed. |
| 2 | Invalid command line (clap): unknown flag, bad value, `--depth 0`, conflicting flags. |
| SIGPIPE | When stdout is closed (`elx \| head`), elx is killed by SIGPIPE silently, like `ls`. |

## 3. Command-line options

Short flags follow elx's own scheme, not GNU `ls`: `-u`, `-o`, `-G`, `-T`, `-D`, `-L`, `-U`, `-X`, `-v`
and `-F` (partly) mean something else there. This is deliberate; scripts call `ls` directly and
are not affected by an `ls` alias.

### 3.1 Views

| Flag | Effect |
|---|---|
| (none) | Grid view. |
| `-l`, `--long` | Long view (one entry per line with metadata columns). |
| `-T`, `--tree` | Tree view. Combined with `-l`, metadata columns are printed before the tree branches. |
| `-L`, `--depth <N>` | Maximum tree depth, N ≥ 1. Implies `--tree`. `-L 1` shows only the top level. |
| `-1`, `--one-per-line` | Grid view prints one entry per line. |
| `-R`, `--recursive` | Like `ls -R`: the directory's entries, then every subdirectory as its own `path:` section (in the selected grid or long view). Collapsed directories (section 6.3) are listed but get no section. Conflicts with `-T` and `--depth`. |
| `-d`, `--directory` | List directory operands themselves (like files), not their contents: `elx -ld */`. |

### 3.2 Appearance

| Flag | Effect |
|---|---|
| `--color[=WHEN]`, `--no-color` | Colors: `always` (also bare `--color`), `never` (= `--no-color`), `auto`: only on a terminal, not with a non-empty `NO_COLOR`, an unset or empty `TERM`, or `TERM=dumb`. Without the flag the config value applies, still subject to `NO_COLOR` and `TERM`. |
| `--icons[=WHEN]`, `--no-icons` | Icons: `always`, `never`, `auto`: on a terminal (`TERM` set and not `dumb`) when a Nerd Font is installed, i.e. a file named `*NerdFont*` exists under `/usr/share/fonts`, `/usr/local/share/fonts`, `$XDG_DATA_HOME/fonts` or `~/.fonts`. The terminal's actual font cannot be detected; set `never` if it is not a Nerd Font. |
| `--hyperlinks[=WHEN]`, `--no-hyperlinks` | OSC 8 hyperlinks: `always`, `never`, `auto`: on a terminal with `TERM` set and not `dumb`, `linux`, `linux-*` or `vt` plus a digit (`vt100`, ...; consoles without OSC 8; `vte-*` is a terminal that has it). |
| `--theme <NAME\|PATH>` | Theme file to use, over the config's `[theme]` (section 4.5). A missing file or name is a command-line error. |
| `--no-theme` | Built-in theme only: no theme file, no `[theme]` keys from the config. |
| `-F`, `--classify` | Append an indicator like `ls -F`: `/` directory, `@` symlink, `*` executable file, `\|` FIFO, `=` socket. A symlink shown with `-> target` (long and tree views) gets none, like `ls -lF`; a symlink to a directory gets `@`, not `/`. |
| `-o`, `--octal` | Permissions column in octal (`0755`). Overrides `long.permissions_format`. |
| `--bytes` | Exact sizes in bytes in the size column (`17378`), right-aligned, no unit. |
| `--total-size` | A directory's size is the total of everything below it, like `du --apparent-size -x`: the sizes of all files, links (their own size, not followed) and special files in the subtree, hidden and ignored ones included; directories' own sizes are not counted, an empty directory is `0 B`. Hard links count once, under their smallest path. Mount points are not entered: directories listed in `/proc/self/mountinfo` below the measured one (another disk, `/proc`, a separately mounted btrfs subvolume such as `/home` or `/.snapshots`, and bind mounts of the same file system, which `du -x` counts twice). A btrfs subvolume that is only a directory (`btrfs subvolume create`, container storage, snapshots kept in the tree) is counted like one, snapshots at their full logical size. Without a readable mount table, every device change is a boundary, as with `du -x`. Sizes are logical: btrfs compression and shared extents are not visible through `stat`. Unreadable parts are reported on stderr like listing errors (exit status 1) and not counted. Every subtree is walked in full, whatever `--depth` and `collapse` say, so this is slow on big trees and off by default. The total is shown in the size column and used by `-S` and `--larger`/`--smaller` with `-D` (`elx -D --larger 1G --total-size`). |

WHEN values need `=` (`--color=never`), so a following path is never taken as a value. The later
of `--x` and `--no-x` wins.

### 3.3 Filtering

| Flag | Effect |
|---|---|
| `-a`, `--all`, `-A`, `--almost-all` | Show dotfiles. Activates the `[all]` config section. `-A` is the same as `-a`: elx never lists `.` and `..`. |
| `-aa`, `-u`, `--unrestricted` | Disable all filtering: dotfiles shown, gitignore `show`, `.ignore`/`.elxignore` off, config ignore patterns off. `--ignore` from the command line still applies. Also activates `[all]`. |
| `-G`, `--no-git-ignore` (hidden alias `--nogit`) | Same as `--git-ignore show`. Conflicts with `--git-ignore`. |
| `--no-git`, `--git` | `--no-git`: no git at all, as if there were no repository: no repository is opened, no git column, gitignored entries look like any other (`git_ignore` becomes `show`). `--changed` with it is a command-line error. `--git` turns git back on over `git = false` in the config; the later of the two wins. |
| `--git-ignore <hide\|dim\|show>` | What to do with gitignored entries (section 5.2). |
| `--ignore <GLOBS>` | Extra ignore patterns, comma-separated or repeated, gitignore syntax. Appended after config patterns, so they win over them. |
| `--no-config-ignore` | Drop `ignore` patterns that come from the config (including mode sections). |
| `--only <GLOBS>` | Show only files matching the patterns (gitignore syntax). With `-D`, match directories instead. |
| `-D`, `--dirs-only` | Show only directories. Symlinks to directories are not directories here (like `find -type d`). |
| `--files-only` | Show only non-directories. |
| `--changed` | Show only entries with git status U, M, A, D or ?, plus the directories leading to them. Deleted files no longer exist on disk, so only their parent directories appear. Outside a git repository a warning is printed on stderr and nothing matches. |
| `--larger <SIZE>`, `--smaller <SIZE>` | Show only files whose size is strictly above / below SIZE: bytes, or a number (decimals allowed) with `K`, `M`, `G`, `T`, 1024-based like the size column; case-insensitive, an optional `B`/`iB` suffix is accepted (`500`, `1.5M`, `2GiB`). With `-D`, directories are matched instead (by their own size, or their total with `--total-size`). Symlinks: the link itself. |
| `--newer <AGE\|DATE>`, `--older <AGE\|DATE>` | Show only files modified at or after / before a point in time: an age counted back from now (`30s`, `30m`, `2h`, `3d`, `1w`) or a local date `2026-11-01` (midnight) or `"2026-11-01 14:00"`. With `-D`, directories are matched instead (by their own mtime). |
| `--filter <NAMES>` | Apply named profiles from the config (`[filter.NAME]`, section 4.3), comma-separated or repeated. Their `only` patterns are added to `--only`, their `ignore` patterns to `--ignore` (before the command-line ones, so `--ignore '!x'` still re-includes). An unknown name is a command-line error (exit 2) that lists the defined names. |
| `--collapse <GLOBS>` | Tree view: show matching directories without descending into them. Appended to config patterns. |
| `--no-collapse` | Ignore configured collapse patterns. Conflicts with `--collapse`. |

### 3.4 Sorting

| Flag | Equivalent |
|---|---|
| `--sort <KEY>` | `name`, `name_natural`, `extension`, `size`, `modified`, `created`, `git_status`, `none`. Unknown keys are an error listing the valid ones. |
| `-t` | `--sort modified`, newest first. |
| `-S` | `--sort size`, largest first. |
| `-X` | `--sort extension`. |
| `-v` | `--sort name_natural`. |
| `-U` | `--sort none` (filesystem order). |
| `-r`, `--reverse` | Flip the order in effect: `-tr` is oldest first, `-r` alone is Z→A. |
| `--dirs-first` / `--dirs-last` / `--dirs-mixed` | Directory grouping. |
| `--dotfiles-first` | Dotfiles before other entries within their group. |
| `--case-sensitive` | Case-sensitive name/extension comparison. |

Among `-t -S -X -v -U --sort`, the last one on the command line wins.

### 3.5 Utility

| Flag | Effect |
|---|---|
| `--init-config` | Write the default config template (section 4.4) to the config path. Fails if the file exists. |
| `--print-config` | Print the effective settings for this invocation (config + active sections + flags) and exit. The first lines name the config file, the active sections and the theme. The output is informational, not a valid config file. |
| `--print-theme` | Print the theme in effect as a theme file (section 4.5) and exit. |
| `--completions <bash\|zsh\|fish\|elvish\|powershell>` | Print a shell completion script. |
| `--man` | Hidden, for packaging: print the man page (roff). `make install` installs it with the completions. |
| `--help` / `-V`, `--version` | Help / version. |
| `-h` | Accepted and ignored, for `ls -lh` habits (sizes are human-readable unless `--bytes`). It is not help. |

## 4. Configuration

### 4.1 Sources and precedence

1. Built-in defaults.
2. `$XDG_CONFIG_HOME/elx/config.toml` (usually `~/.config/elx/config.toml`). Without a config
   directory (no `XDG_CONFIG_HOME`, no `HOME`, no passwd entry, as in some containers) there is no
   config file and no theme file: elx does not read a `config.toml` from the working directory, and
   `--init-config` fails.
3. Environment variables `ELX_<KEY>`, e.g. `ELX_ICONS=false`; `__` separates nested keys, so
   `ELX_LONG__HEADERS=false` sets `[long] headers`. Variables whose first part is not a config key
   (`ELX_FOO`) are ignored. Values are read as TOML values, so a list needs TOML syntax:
   `ELX_IGNORE='["*.log", "*.tmp"]'`; a bare `ELX_IGNORE=*.log` is not a list and is reported.
4. Mode sections, in this order, each only when its mode is active:
   `[long]` (`-l`), `[all]` (`-a`/`-u`), `[tree]` (`-T`/`-L`), `[when_not_tty]` (stdout is not a
   terminal).
   A key set in a section replaces the value from the previous layer; unset keys inherit.
5. Command-line flags, which always win.

Problems in the config are reported on stderr as `elx: config: ...` and only the affected key is
dropped; the rest of the config still applies:

- an unknown key (a typo, or a key added in a newer elx) is reported as unknown and ignored;
- a key with a bad value (wrong type, `depth = 0`): the error, then `key ignored`; the key falls back
  to its built-in default. A bad element in a list (`ignore = [1, "a"]`) drops the whole list.

Only a file that cannot be parsed at all (TOML syntax error) falls back to the built-in defaults
for everything. None of this affects the listing or the exit status, so a broken config does not
break scripts or prompts that call elx.

### 4.2 Top-level keys

| Key | Type | Default | Meaning |
|---|---|---|---|
| `icons` | `"auto"\|"always"\|"never"` or bool | `"auto"` | Nerd Font icons before names (see `--icons`); `true` = always, `false` = never. |
| `color` | bool | `true` | ANSI colors. |
| `classify` | bool | `false` | Indicators as `-F`. |
| `git` | bool | `true` | `false`: as `--no-git`. |
| `git_ignore` | `"hide"\|"dim"\|"show"` or bool | `"dim"` | Gitignored entries; `true` = `hide`, `false` = `show` (pre-0.2 format). |
| `ignore` | list of patterns | `[]` | Ignore patterns, gitignore syntax (section 5.3). |
| `collapse` | list of patterns | dependency/build/VCS dirs | Tree collapse patterns (section 6.3). Default: `.git`, `node_modules`, `target`, `.venv`, `venv`, `__pycache__`, `.mypy_cache`, `.pytest_cache`, `.ruff_cache`, `.tox`, `.gradle`, `.next`, `.nuxt`, `.svelte-kit`, `.terraform`, `.zig-cache`, `zig-cache`, `.direnv`. Setting it replaces the list; `[]` expands everything. |
| `show_hidden_summary` | bool | `true` | Hidden-entries footer (section 5.6). |
| `depth` | integer ≥ 1 | unset (unlimited) | Default tree depth. `0` is a config error. |
| `schema_version` | integer | — | Accepted and ignored, so configs from 0.1.x still load. |

### 4.3 Tables

`[hyperlinks]`: `enabled` (true), `files` (true), `dirs` (false), `symlinks` (true),
`executables` (true). Which entries get an OSC 8 `file://` link; checked in the order
directory → symlink → executable (any x bit) → other file.

`[long]`:

| Key | Default | Meaning |
|---|---|---|
| `columns` | `["git", "permissions", "links", "owner", "group", "size", "date", "name"]` | Column order. |
| `headers` | `true` | Underlined header row (`Git Mode Link User Group Size Date Name`). |
| `autohide_columns` | `true` | Drop columns that are empty for every shown entry (in practice the git column outside a repo or with no changes). |
| `permissions_format` | `"symbolic"` | `symbolic`, `octal`, `both`, `none`. |

`[long]` is also a mode section: it accepts every mode key below and applies them with `-l`.

`[theme]`: `file`, `ls_colors`, `[theme.colors]` and `[theme.icons]`, see section 4.5.

`[filter.NAME]`: a named filter profile for `--filter NAME`, with `only` and `ignore` (lists of
patterns, default empty). No profiles are defined by default. Profiles come from the config, so
`-u` and `--no-config-ignore` do not drop their `ignore` patterns: asking for the profile on the
command line is explicit.

`[sort]`: `by` (`name`), `secondary_by` (unset), `ignore_case` (true), `reverse` (false),
`group_dirs` (`first` / `last` / `mixed`, default `first`), `dotfiles_first` (false).

`[long]`, `[all]`, `[tree]`, `[when_not_tty]`: mode sections, all keys optional:
`icons`, `color`, `classify`, `git_ignore`, `ignore`, `collapse`, `one_per_line`, `group_dirs`,
`depth`, and the `[hyperlinks]` and `[sort]` keys as subtables (`[tree.sort]`,
`[long.hyperlinks]`; `ELX_TREE__SORT__BY=size`). Subtable keys left unset inherit one by one,
like the other mode keys.
Lists replace the global list rather than extending it. `group_dirs` and `sort.group_dirs` set the
same value; when a section has both, `sort.group_dirs` wins.
A `depth` in a mode section limits the tree but does not turn tree view on (only `-L`/`--depth` do).
In `[when_not_tty]`, `icons`, `color` and `one_per_line` default to `"never"`, `false` and `true`
per key: setting one key in the section (or via `ELX_WHEN_NOT_TTY__*`) keeps the others. Hyperlinks are always disabled when stdout is not a terminal
unless `--hyperlinks=always` is given, so `hyperlinks.enabled` has no effect in `[when_not_tty]`;
its per-type keys still apply with `--hyperlinks=always`.

### 4.4 Default template

`--init-config` writes a commented template with every key, set to the built-in defaults
(except `[when_not_tty]`, which it spells out, and commented examples).

### 4.5 Theme

Colors come from a theme, in layers; each key replaces only itself:

1. The built-in theme (the colors listed in section 6).
2. `LS_COLORS`, only with `[theme] ls_colors = true` (off by default, so a dircolors setup does not
   change elx's look by itself).
3. A theme file: `[theme] file` if set, otherwise `theme.toml` next to `config.toml` when it exists.
4. `[theme.colors]` keys in `config.toml` (and `ELX_THEME__COLORS__<ROLE>`).
5. `--theme NAME|PATH`: replaces layer 3 and goes on top of layer 4.

`--no-theme` uses the built-in theme alone (no `LS_COLORS` either); of `--theme` and `--no-theme`
the later one wins.

**`LS_COLORS`** maps `fi` → `file`, `di` → `dir`, `ln` → `symlink` and `symlink_dir`, `or` →
`broken_symlink`, `ex` → `executable`, `pi` → `pipe`, `so` → `socket`, `bd` and `cd` → `device`, and
`*.ext` patterns to `[colors.extensions]` (case-insensitive, like the extension table; `*.tar.gz`
works as a compound extension). The other keys (`no`, `rs`, `mh`, `tw`, `ow`, `st`, `su`, `sg`, `ca`,
`do`, `mi`, `lc`, `rc`, `ec`, `cl`), patterns that are not `*.ext` (`*~`), `ln=target` and values
that are not SGR parameter lists are skipped silently: the variable belongs to dircolors, not to
the elx config. SGR parameters: `0`, `1`, `2`, `3`, `4`, `5`, `7`, `9`, `30`–`37`, `90`–`97`, `39`,
`40`–`47`, `100`–`107`, `49`, `38;5;N`, `38;2;R;G;B`, `48;5;N`, `48;2;R;G;B`; others are ignored.
`--print-theme` writes these styles in elx's own syntax.
A value containing `/` or ending in `.toml` is a path (`~/` is expanded; relative paths are
relative to the config directory in `file`, to the working directory in `--theme`); any other
value is a name, `themes/NAME.toml` in the config directory.

A theme file holds the `[theme]` tables without the `theme.` prefix: `[colors]`,
`[colors.extensions]`, `[icons]`, `[icons.names]`, `[icons.extensions]` and `[icons.dirs]`. `--print-theme` prints the theme in effect in this form, so its output is
a complete theme file.

Problems are handled like config problems (section 4.1): an unknown role (with a "did you mean"
hint), a value that is not a string or a number, or a bad style is reported and that key is
skipped; a theme file that cannot be parsed is ignored as a whole. A missing `--theme` file or
name is a command-line error (exit 2) that lists the themes in `themes/`; a missing `[theme] file`
is reported and the theme file layer is skipped.

**Styles** use git's color syntax: words separated by spaces, up to two colors (foreground, then
background) and any number of attributes. Colors: `normal` (leaves that color unset),
`default` (the terminal's own color), `black`, `red`, `green`, `yellow`, `blue`, `magenta`,
`cyan`, `white`, the same with a `bright` prefix (`brightblue`), `0`–`255` (256-color palette)
and `#rrggbb`. Attributes: `bold`, `dim`, `italic`, `ul`/`underline`, `blink`, `reverse`,
`strike`; `no-` (or `no`) before one turns it off. Words are case-insensitive. A style replaces
the built-in style of its role as a whole: `dir = "bold"` is bold without blue. The exception is
`name_ignored`, which is laid over the name's style: colors it sets replace the name's, its
attributes are added, and `no-` attributes remove theirs (`name_ignored = "no-bold brightblack"`
gives the pre-theme look of grey, non-bold names).

**Roles** (`[colors]` keys) and built-in styles: `file` normal, `dir` bold brightblue,
`symlink` brightcyan, `executable` bold brightgreen, `symlink_dir` brightcyan, `broken_symlink` brightred,
`pipe` yellow, `socket` bold magenta, `device` bold yellow (block and character), `symlink_target` brightcyan,
`name_ignored` dim (gitignored names in `dim` mode; laid over the name style, see below), `size` brightgreen, `date`
brightcyan, `owner`/`group` brightyellow, `header` ul, `perm_type_dir` brightblue,
`perm_type_file` white, `perm_type_other` brightcyan, `perm_read` brightyellow, `perm_write`
brightred, `perm_exec` brightgreen, `perm_setuid` (`s`) brightmagenta, `perm_setuid_noexec`
(`S`) magenta, `perm_sticky` (`t`) brightcyan, `perm_sticky_noexec` (`T`) cyan, `perm_none`
(`-`) white, `perm_octal` brightyellow, `git_conflict` brightred, `git_modified` brightyellow,
`git_added` brightgreen, `git_deleted` brightred, `git_untracked` brightblue, `git_ignored`
white, `collapsed` brightblack, `summary` brightblack.

**`[colors.extensions]`**: styles for regular, non-executable files by extension, lowercase.
The compound extension (the last two segments, `tar.gz` for `backup.2024.tar.gz`) is tried
before the last one (`gz`); a leading dot does not start an extension (`.bashrc` has none).
Directories, links and executables keep their role (`build.sh` with an x bit is `executable`).

**Icons** (`[icons]`): the kind keys `dir`, `file`, `executable`, `symlink`, `symlink_dir`,
`broken_symlink`, `pipe`, `socket`, `device` replace the built-in icon of that kind;
`[icons.names]` (exact file name), `[icons.extensions]` (`rs`, `tar.gz`) and `[icons.dirs]`
(directory name) add to the built-in tables, keys case-insensitive. At each step of the lookup
(section 6.4) the theme's table is checked before the built-in one, so an extension set in the
theme does not beat a built-in exact name (`Cargo.toml` keeps its icon when `toml` is set).
Values are non-empty strings: the glyph itself or a TOML escape, `"\uf115"` (4 hex digits) or
`"\U000f0338"` (8, needed for codes above FFFF such as the Material Design range). Icons are
drawn in the name's style. `--print-theme` writes them escaped, so the file reads without a Nerd Font.

## 5. Filtering

### 5.1 Pipeline

For each listed directory, entries are dropped in this order:

1. Dotfiles (unless `-a`/`-u`).
2. Gitignored entries, only when `git_ignore = "hide"` and only inside a git repository. An entry
   is gitignored when git status reports it as ignored (`.gitignore`, `.git/info/exclude`, the
   global excludes file), so tracked files that match a pattern stay visible, as in git.
   A directory is gitignored only when a pattern matches the directory itself, not because
   everything inside it is ignored (`src/` holding only `*.log` files stays visible).
   When the listed path is itself inside an ignored directory (`elx target`), nothing below it is
   hidden for this reason; entries are still marked `!`.
3. `.ignore` and `.elxignore` files (unless `-u`).
4. `ignore` patterns (config, then `--ignore`).

An ignored directory is not descended into. Ignore patterns never apply to the listed root itself.
After the walk, the post-filters `--changed`, `--only`, `-D`, `--files-only`, `--larger`,
`--smaller`, `--newer`, `--older` are applied
(section 5.5), then entries are sorted.

### 5.2 `git_ignore` modes

- `hide`: gitignored entries are not listed.
- `dim`: listed, name dimmed (only when colors are on; otherwise they look normal): the
  `name_ignored` style (section 4.5) is laid over the name's own style, so an ignored directory
  stays recognizably a directory.
- `show`: listed normally.

In `dim`/`show`, the long view git column shows `!` for them.

### 5.3 Ignore pattern syntax

`ignore`, `--ignore`, `--only` and `collapse` use gitignore syntax rooted at the listed path:

- `*.log` matches at any depth; `/build` or `src/gen` (a pattern containing `/`) is anchored to
  the listed directory.
- A trailing `/` matches directories only.
- The last matching pattern wins; `!pattern` re-includes. Example:
  `--ignore '*.log' --ignore '!keep.log'`.
- As in git, a file inside an excluded directory cannot be re-included.

### 5.4 `.elxignore`

Same syntax and placement rules as `.gitignore` (per directory, applies to the subtree), honoured
regardless of `git_ignore` and of whether the directory is a git repository. Disabled by `-u`.

### 5.5 Post-filters

An entry passes when it satisfies every active filter:

- type: `-D` → directory, `--files-only` → not a directory;
- `--only`: files (or directories with `-D`) matching a pattern; without `-D`, directories
  never match `--only` themselves;
- `--changed`: git status U, M, A, D or ?;
- `--larger`, `--smaller`, `--newer`, `--older`: like `--only`, matched against files, or
  directories with `-D`; without `-D`, directories never match them themselves.

A directory whose children were read is kept if it passes itself or if any child is kept, so the
tree always shows the path to every match; directories left empty are pruned.
Directories whose children were not read (the `--depth` limit, collapsed directories, all
directories in grid/long view) are kept only if they pass themselves. So
`elx --files-only` without `-T` shows no directories, and `--only` drops a collapsed `target`.

### 5.6 Hidden-entries footer

When `show_hidden_summary = true`, a line reports what the listing left out. If stdout is a terminal it
follows the listing in dark grey; if stdout is piped or redirected but stderr is a terminal, it goes to
stderr (uncolored), so `elx | grep` and `elx > list.txt` do not lose entries silently. With neither a
terminal, nothing is printed.

```
4 hidden: 3 dotfiles (-a), 1 gitignored (-G)
```

Reasons, with the flag that reveals them: `dotfiles (-a)`, `gitignored (-G)` (only while
gitignored entries are actually hidden), `by --ignore`, `by config pattern (--no-config-ignore)`,
`by ignore files (-u)` (`.ignore`/`.elxignore`, checked with the same rules the walk uses), and
`for several reasons (-u)`. Each entry is counted once. An entry matching a `--ignore` pattern
counts as `by --ignore` whatever else applies, since no flag undoes it; patterns from `--filter`
profiles count the same way. An entry hidden for more than one of the other reasons (gitignored
and in `.elxignore`, say) counts as `for several reasons`: `-a`, `-G` or `--no-config-ignore`
alone would not show it, `-u` does. An entry none of the reasons explains (created during the
walk) is not counted. Entries that could not be read are listed (section 6.2), not counted here.
Only non-zero reasons appear; nothing is printed when nothing was hidden. Counted per listed
directory, including every directory walked in tree view, but not inside collapsed directories or
beyond `--depth`.
Entries removed by post-filters (section 5.5) are not counted.
Disable the line with `show_hidden_summary = false` or `ELX_SHOW_HIDDEN_SUMMARY=false`.

## 6. Views

### 6.1 Grid

- Names (with icon and classify suffix) are laid out in columns, filled top to bottom then left to
  right, with two spaces between columns, like `ls -C`.
- All entries on one line if they fit; otherwise the largest column count that fits the terminal.
- Width comes from the terminal stdout is on; when stdout is piped (a grid there needs
  `one_per_line = false` in `[when_not_tty]`), from `COLUMNS` like `ls`, then from a terminal on
  stderr or stdin, otherwise 80. Display width is Unicode-aware.
- `one_per_line` (or `-1`, or non-TTY default) prints one name per line.

### 6.2 Long

One line per entry: configured columns separated by a space, each padded to the widest value
(the header width counts when headers are on). `links` and `size` are right-aligned, the rest
left-aligned.

| Column | Content |
|---|---|
| `git` | One character: `U` unmerged/conflict (red), `M` modified (yellow), `A` added/staged (green), `D` deleted (red), `?` untracked (blue), `!` ignored (grey), blank otherwise. |
| `permissions` | `symbolic`: `drwxr-xr-x` with type letter `d - l p s c b`, `s/S` for setuid/setgid, `t/T` for sticky. Colors: type blue (dir), grey (file), cyan (other); `r` yellow, `w` red, `x` green, `s/S` magenta, `t/T` cyan. `octal`: `0755` (4 digits including special bits). `both`: symbolic then octal. `none`: empty. |
| `links` | Hard link count. |
| `owner`, `group` | Name, or numeric id when unknown. Yellow. |
| `size` | Devices: `major, minor`. Otherwise bytes `n B` below 1024, otherwise one decimal with `K M G T` (1024-based); exact bytes with `--bytes`. Directories: their own size, or the subtree total with `--total-size`. Green. |
| `date` | Modification time, local: `%b %d %H:%M` (e.g. `Nov 28 20:42`), or `%b %d  %Y` (e.g. `Mar 14  2019`) when older than six months or in the future, like `ls`. Cyan. |
| `name` | Icon, colored name, classify suffix, ` -> target` for symlinks (target cyan, not resolved). |

An entry that `readdir` returns but `lstat` cannot read (inside a directory with read but no search
permission) is still listed, like `ls`: the error goes to stderr (exit status 1), the permissions are
the type letter from `readdir` followed by `?????????`, and every other column shows `?`. It sorts as
size 0 with no time, and size and time filters never match it.

### 6.3 Tree

```
├── link -> src
├── src
│   └── main.rs
├── target … 1
└── README.md
```

- The root itself is not printed; its children are the top level.
- Branches use `├── └── │`.
- With `-l`, the long columns are printed in front of each tree line.
- Collapsed directory: `name … N`, where N is the number of direct entries in it (counted with
  one `read_dir`, unfiltered). Its contents are not read. The marker appears only in tree view.
- Depth: `--depth` / `depth`, default unlimited.

### 6.4 Names and safety

- Control characters, bidirectional formatting characters and invisible ones that make names look
  alike (zero-width space U+200B, word joiner and invisible operators U+2060–2064, BOM U+FEFF, soft
  hyphen U+00AD, Hangul fillers U+115F/U+1160/U+3164/U+FFA0, line and paragraph separators
  U+2028/U+2029, U+034F, U+17B4/U+17B5, U+180E, U+E0001) in names and symlink targets are escaped
  (`\n`, `\u{1b}`, `\u{200b}`, ...); ZWJ, ZWNJ, variation selectors and tag characters are kept,
  emoji sequences, flags and several scripts need them; and `\` becomes `\\`, so names cannot inject terminal
  sequences and escaped output is unambiguous. Bytes that are not valid UTF-8 are shown as `\xNN`
  (`bad\xffname`), not replaced, so two such names never look the same; owner and group names
  are escaped the same way; icons from a theme with control or bidirectional characters are refused; the same applies to
  directory headers. Sorting compares names as text with those bytes replaced, then by the raw bytes.
- Name colors come from the theme (section 4.5), by entry kind, checked in this order: broken
  symlink, symlink to a directory, symlink, directory, FIFO, socket, block or character device,
  executable (a regular file with any x bit), then `[colors.extensions]`, then `file`.
  Gitignored in `dim` mode: the name style with `dim` added.
- Hyperlinks: `file://HOST/path` URI, like GNU ls: the host name (so a terminal can tell a link
  from another machine over ssh), then the absolute path with `..` resolved through the file
  system (the entry itself is not resolved when it is a symlink), percent-encoded except
  `A-Z a-z 0-9 - . _ ~ /`.
- Icons (Nerd Fonts v3), in the name's style (including `name_ignored`): links and special
  files get their kind's icon (`symlink`, `symlink_dir`, `broken_symlink`, `pipe`, `socket`,
  `device`). A directory gets an icon by its name (`.git`, `src`, `node_modules`, ...), else
  `dir`. A file gets one by exact name (`Cargo.toml`, `Makefile`, `PKGBUILD`, ...), then by
  compound extension (`tar.gz`), then by last extension, else `executable` or `file`. Names
  and extensions match case-insensitively. A symlink to `src` gets `symlink_dir`, not the `src` icon:
  the icon says what the entry is, the ` -> target` says where it points.

## 7. Sorting

Comparison order for two entries:

1. Directory grouping (`group_dirs`). Symlinks to directories count as directories.
   Never affected by `reverse`. `[sort] group_dirs` is the base value; mode sections and
   `--dirs-first/--dirs-last/--dirs-mixed` override it like any other mode key (section 4.1).
2. `dotfiles_first`. Never affected by `reverse`.
3. Primary key, reversed when `reverse` is on.
4. `secondary_by` key, if set, also reversed.

Keys: `name` (string, case-insensitive by default; compared by Unicode code point after Unicode
lowercasing, not by the locale's collation, so `ä` sorts after `z`, `Z` and `z` tie before the exact
name decides, and Turkish `I`/`ı` rules do not apply, whatever `LANG`/`LC_COLLATE` say; bytes that
are not UTF-8 compare as U+FFFD, then by the raw name), `name_natural` (digit runs compared as
numbers: `v2 < v10`; runs beyond `u64` compare as equal and the name decides), `extension` (then name), `size`, `modified`, `created`,
`git_status` (U, M, A, D, ?, !, clean), `none` (filesystem order).
`-t` and `-S` sort their key descending (newest/largest first) without touching `reverse`, so ties
still go by name A→Z, as in ls; `-r` then reverses the whole order, ties included. In tree view every directory's children are sorted the same
way. Entries whose keys are equal (same size, same time, names equal but for case) are ordered by
the exact name, also reversed by `-r`, so the order never depends on the walk. `none` keeps the
order the filesystem returns (`read_dir`), like `ls -U`.

## 8. Git integration

- The repository is discovered from the listed path upwards (gix). A nested repository or submodule
  met during the walk gets its own git status and `.gitignore` rules for its subtree; inside it only
  its own status counts, even when the outer repository ignores the whole directory. Outside a repository there is no
  git status and `.gitignore` files are not honoured (`.elxignore` is).
- Statuses: index vs HEAD (`A`, `D`, `M`) and worktree vs index (`M`, `D`), untracked (`?`),
  ignored (`!`), conflicts (`U`).
- Git status is computed only for the listed path (a pathspec), not the whole repository, so
  `elx some/subdir` stays fast in a large repository.
- It is computed only when something uses it: the git column (`-l`, `-lT`, when `[long] columns`
  has `git`), `git_ignore = "dim"` or `"hide"`, `--changed`, sorting by `git_status`. So
  `elx -G` in the grid or tree view opens no repository. `--no-git` / `git = false` never do.
- Directories get a summary status: `M` if any descendant is conflicted/modified/added/deleted, otherwise `?`
  if any descendant is untracked. Ignored descendants do not mark the directory.
- An entry inside an ignored directory is ignored.
- When git reports several statuses for one path (e.g. deleted from the index and ignored), the most
  important one is kept: U, D, M, A, ?, !. So a staged change is never hidden as ignored.
- Paths are matched by canonical absolute path of the parent directory (the final symlink is not
  followed), so listing through a symlinked directory or a relative path gives the same statuses.
- elx never runs commands from a repository: filter drivers (`filter.<name>.clean`, `.smudge`,
  `.process`) from its config are ignored, so listing an unpacked archive that contains a `.git`
  is safe. A file that only compares equal through a clean filter (git-lfs) can show `M` after its
  modification time changed. Submodules are compared by commit only (a dirty submodule work tree
  does not mark it `M`).
- A staged rename shows as `M` on the new path.
