# Configuring elx

This guide walks through the config: where it lives, how its parts combine, and recipes for the
usual changes. [SPEC.md](../SPEC.md) is the reference for every key and flag; this is the
tutorial.

## Start here

```sh
elx --init-config           # writes ~/.config/elx/config.toml with every key, commented
elx --print-config -lT      # what this command line ends up with, after every layer
elx --print-theme           # the colors and icons in effect, as a theme file
```

The config is `$XDG_CONFIG_HOME/elx/config.toml`, usually `~/.config/elx/config.toml`. Every key
is optional: an empty file, or none at all, means the built-in defaults.

A mistake never breaks the listing. A typo or a key from a newer elx is reported on stderr and
only that key is skipped:

```
elx: config: unknown key `colrs` ignored
elx: config: unknown key `theme.colors.dri` ignored (did you mean `dir`?)
```

Only a file that is not valid TOML at all falls back to the defaults as a whole.

## How settings combine

Settings are applied in layers; a later layer wins, and a key a layer does not set keeps the value
from the layer before it:

1. built-in defaults;
2. the top of `config.toml` (and `[sort]`, `[hyperlinks]`, `[long]`'s own keys);
3. environment variables `ELX_*`;
4. mode sections, each only while its mode is on: `[long]` (`-l`), `[all]` (`-a`, `-u`),
   `[tree]` (`-T`, `-L`), `[when_not_tty]` (output is piped or redirected);
5. command-line flags.

So the config says what you usually want, the mode sections adjust it for one view, and flags
override everything for one command:

```toml
git_ignore = "hide"      # gitignored files out of the way...

[tree]
git_ignore = "dim"       # ...but greyed out in the tree, to see the whole project

[all]
classify = true          # with -a, show / @ * after names
```

`elx -T` now dims ignored files; `elx -T --git-ignore=show` shows them normally for that one
command. When a setting seems to have no effect, `elx --print-config` with the same flags shows
the final value and the sections that were active.

### Mode sections

Mode sections accept `icons`, `color`, `classify`, `git_ignore`, `ignore`, `collapse`,
`one_per_line`, `group_dirs`, `depth`, and the `[hyperlinks]` and `[sort]` keys as subtables:

```toml
[tree]
depth = 3                # default depth for -T; -L still overrides it

[tree.sort]
by = "name_natural"      # v2 before v10 in the tree only

[long.hyperlinks]
dirs = true              # clickable directories in the long view
```

Lists in a mode section replace the list from the config instead of extending it, so a section
can drop a pattern. Repeat the patterns you want to keep.

`[when_not_tty]` applies when elx writes to a pipe or a file. By default it turns icons and
colors off and prints one name per line, so `elx | grep x` gets plain names. Setting one key
there keeps the defaults of the others.

### Environment variables

Any key can come from the environment: `ELX_<KEY>`, with `__` between nested keys.

```sh
ELX_ICONS=never elx
ELX_LONG__HEADERS=false elx -l
ELX_TREE__SORT__BY=size elx -T
```

They sit between the config file and the mode sections. Variables whose first part is not a config
key (`ELX_FOO`) are ignored. Values are TOML values, so lists keep their brackets and quotes:
`ELX_IGNORE='["*.log", "*.tmp"]'`.

## Recipes

### Hide things

```toml
ignore = ["*.log", "*.tmp", "!keep.log"]   # gitignore syntax; ! re-includes; the last match wins
git_ignore = "hide"                         # "hide", "dim" (greyed out) or "show"
```

Patterns without a `/` match at any depth; `/build` or `src/gen` are relative to the listed
directory. A per-project `.elxignore` file works like `.gitignore` without needing a git
repository. A footer says what was left out and which flag shows it
(`3 hidden: 2 dotfiles (-a), 1 gitignored (-G)`); `-u` turns every filter off.

### Git status and speed

Git status is computed only when something shows it: the git column in the long views,
dimmed or hidden gitignored entries, `--changed`, sorting by `git_status`. In a big repository
it is most of the time a listing takes, so:

```toml
git_ignore = "show"   # grid and tree no longer need git status; -l still shows the git column
```

`git = false` (or `--no-git` for one command) turns git off entirely: no repository is opened,
no git column, nothing is treated as gitignored. `--git` turns it back on for one command.

### Keep trees short

```toml
collapse = [".git", "node_modules", "target", "dist"]
```

Collapsed directories show as one line with their entry count (`target … 1234`) and are not
read. The default list covers the usual dependency and build directories; setting `collapse`
replaces it. `--no-collapse` expands everything for one command, `--collapse NAME` adds one.

### The long view

```toml
[long]
columns = ["git", "permissions", "size", "date", "name"]  # also: links, owner, group
headers = true
autohide_columns = true          # drop the git column when nothing has a status
permissions_format = "symbolic"  # "octal", "both" or "none"
```

`--bytes` shows exact sizes; `--total-size` shows what a directory holds (it walks every
subtree, so it is a flag, not a default).

### Sorting

```toml
[sort]
by = "name"               # name_natural, extension, size, modified, created, git_status, none
secondary_by = "modified" # breaks ties
group_dirs = "first"      # "last" or "mixed"
dotfiles_first = false
reverse = false
```

Names compare by Unicode code point (after lowercasing with `ignore_case`), not by your locale:
`ä` sorts after `z`. `name_natural` also compares digit runs as numbers (`v2` before `v10`).

`-t`, `-S`, `-X`, `-v` and `-U` are shorthands; `-r` reverses whatever order is in effect,
so `-tr` lists the oldest first.

## Filters and profiles

Filters narrow a listing after it is read. In a tree, the directories leading to every match stay:

```sh
elx -T --only '*.rs'          # only Rust files
elx -T --changed              # only what git reports as changed
elx -T --newer 2d             # modified in the last two days (also: 30m, 2h, 1w, 2026-11-01)
elx -D --larger 100M --total-size   # directories holding more than 100 MiB
```

A filter profile saves a set of patterns under a name:

```toml
[filter.rust]
only = ["*.rs", "Cargo.toml", "Cargo.lock"]
ignore = ["target/"]

[filter.docs]
only = ["*.md", "*.txt"]
```

`elx -T --filter rust` applies one; `--filter rust,docs` combines several. `only` patterns are
added to `--only`, `ignore` patterns to `--ignore`.

## Colors and icons

### Where colors come from

The theme is built in layers too:

1. the built-in theme;
2. `LS_COLORS`, only with `[theme] ls_colors = true`;
3. a theme file: `~/.config/elx/theme.toml` if it exists, or the one `[theme] file` names;
4. `[theme.colors]` and `[theme.icons]` in `config.toml`;
5. `--theme NAME|PATH`, which replaces layer 3 and wins over layer 4.

`--no-theme` uses the built-in theme alone. The easiest start is the theme in effect:

```sh
elx --print-theme > ~/.config/elx/theme.toml
```

then edit what you want and delete the rest: keys a theme file does not set keep their built-in
values.

### Style syntax

A style is a few words, as in git's color settings: up to two colors (foreground, then background)
and any attributes.

| Words | Meaning |
|---|---|
| `black red green yellow blue magenta cyan white` | the 8 terminal colors |
| `brightblack` ... `brightwhite` | their bright variants |
| `0`–`255` | the 256-color palette |
| `#rrggbb` | true color |
| `normal` | leave this color as it is |
| `default` | the terminal's own color |
| `bold dim italic ul blink reverse strike` | attributes; `no-bold` etc. turn one off |

```toml
[theme.colors]
dir = "bold #7aa2f7"
executable = "bold brightgreen"
size = "208"
date = "normal"            # no color
git_modified = "bold yellow"
name_ignored = "dim"       # laid over the name's own style, so an ignored directory stays blue

[theme.colors.extensions]
md = "yellow"
"tar.gz" = "red"           # the last two segments count as one extension
```

A style replaces the built-in one as a whole: `dir = "bold"` is bold without blue. The one
exception is `name_ignored`, which is laid over the name's style. Extension colors apply to
regular files only; directories, links and executables keep their own color.

The roles are `file`, `dir`, `symlink`, `symlink_dir`, `broken_symlink`, `executable`, `pipe`,
`socket`, `device`, `symlink_target`, `name_ignored`, the long-view columns (`size`, `date`,
`owner`, `group`, `header`), the permission characters (`perm_*`), the git column (`git_*`),
`collapsed` and `summary`. `elx --print-theme` lists every one with its current style.

### Icons

Icons need a [Nerd Font](https://www.nerdfonts.com/). With `icons = "auto"` elx turns them on
when it finds one installed; if your terminal uses a different font, set `icons = "never"`, or
`"always"` if elx does not detect the font you have.

Every icon can be changed, by entry kind, by exact file name, by extension or by directory name:

```toml
[theme.icons]
dir = "\uf07b"

[theme.icons.names]
justfile = "\ue779"

[theme.icons.extensions]
nix = "\uf313"

[theme.icons.dirs]
".git" = "\ue5fb"
```

TOML escapes are `"\uXXXX"` (4 hex digits) or `"\UXXXXXXXX"` (8, needed for codes above
FFFF such as Material Design icons, `"\U000f0338"`); pasting the glyph itself works too. Your
tables are checked before the built-in ones at each step, so a `toml` extension icon does not
replace the built-in `Cargo.toml` icon. Icons take the color of the name.

### Theme files

A theme file holds the same tables without the `theme.` prefix:

```toml
# ~/.config/elx/themes/night.toml
[colors]
dir = "bold #7aa2f7"
symlink = "#7dcfff"

[icons]
dir = "\uf07b"
```

Keep several in `~/.config/elx/themes/` and pick one per command with `elx --theme night`, or
by default with:

```toml
[theme]
file = "night"            # a name from themes/, or a path (relative to the config directory)
```

### LS_COLORS

If you already have a dircolors setup, elx can start from it:

```toml
[theme]
ls_colors = true
```

The file types (`di`, `ln`, `ex`, ...) and `*.ext` patterns are used; a theme file and your
`[theme.colors]` keys still go on top.

## Troubleshooting

- **A setting has no effect.** Run `elx --print-config` with the same flags. A mode section or a
  flag may override it, or an `ELX_*` variable may be set in your shell.
- **No colors in a pipe.** That is `[when_not_tty]`; `--color=always` forces them, or set
  `color = true` in that section.
- **Squares instead of icons.** The terminal font has no Nerd Font glyphs: install one or set
  `icons = "never"`.
- **A warning about a key.** The message names the key and the problem; the rest of the config
  applies. Unknown keys get a "did you mean" hint when the name is close to a real one.
