# elx

[![AUR elx](https://img.shields.io/aur/version/elx?label=AUR%20elx&logo=archlinux)](https://aur.archlinux.org/packages/elx)
[![AUR elx-bin](https://img.shields.io/aur/version/elx-bin?label=AUR%20elx-bin&logo=archlinux)](https://aur.archlinux.org/packages/elx-bin)
[![Release](https://img.shields.io/github/v/release/rozeraf/elx)](https://github.com/rozeraf/elx/releases/latest)
[![CI](https://github.com/rozeraf/elx/actions/workflows/ci.yml/badge.svg)](https://github.com/rozeraf/elx/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/github/license/rozeraf/elx)](LICENSE)

A fast, configurable `ls` replacement for Linux, with git status, a tree view and
gitignore-aware filtering.

![elx -l and elx -T in a small Rust project](docs/screenshot.png)

## Highlights

- **Git status where you look.** A one-letter column in long and tree views:
  `U` conflict, `M` modified, `A` staged, `D` deleted, `?` untracked, `!` ignored.
  Directories summarize what is inside them. Status is computed only for the path you list,
  so `elx some/dir` stays fast in a big repository.
- **Ignored files greyed out, not gone.** By default entries matched by `.gitignore` are shown
  dimmed; `--git-ignore=hide` hides them, `-G` shows them normally. Tracked files that happen
  to match a pattern stay visible, as in git.
- **Trees that stay readable.** `target`, `node_modules`, `.venv`, `.git` and other dependency
  or build directories are collapsed to one line with an entry count (`target … 1234`).
- **Filters that answer real questions.** `--changed` (only what git sees as changed),
  `--only '*.rs'`, `-D`, `--files-only`, `--newer 2d`, `--larger 1M`, named profiles
  (`--filter rust`), `--ignore` with `!` negation, per-project
  `.elxignore` files, and a footer that says what was hidden and which flag shows it.
- **One config, per-mode overrides.** `[long]`, `[all]`, `[tree]` and `[when_not_tty]` sections
  change settings only while that mode is on. `--print-config` shows what a command line
  actually uses.
- **Fast.** A parallel directory walk: a 51 000-file tree in about a quarter of a second,
  `-l` on a 30 000-file directory about as fast as GNU `ls -l` (4-core laptop, warm cache).

## Install

**From source** (Rust 1.88 or newer):

```sh
git clone https://github.com/rozeraf/elx && cd elx
make install                               # ~/.local/bin/elx, man page and completions
make && sudo make install PREFIX=/usr/local  # system-wide
```

**With cargo** (binary only, no man page or completions):

```sh
cargo install --locked --git https://github.com/rozeraf/elx
```

**Prebuilt binary** (x86_64 Linux, glibc 2.34 or newer): `elx-X.Y.Z-x86_64-unknown-linux-gnu.tar.gz`
from the [GitHub releases](https://github.com/rozeraf/elx/releases) holds the binary, the man page,
completions and these docs; checksums are next to it (`.b2`, `.sha256`).

**Arch Linux:** from the AUR, built from source ([elx](https://aur.archlinux.org/packages/elx)) or
the prebuilt release binary ([elx-bin](https://aur.archlinux.org/packages/elx-bin)):

```sh
yay -S elx        # or: paru -S elx-bin
```

Or `pacman -S elx` from the [raf](https://github.com/rozeraf/raf-repo) repository (see its README
for the signing key and the `pacman.conf` section).

Icons need a [Nerd Font](https://www.nerdfonts.com/). With the default `icons = "auto"`, elx
turns icons on when a Nerd Font is installed; if your terminal uses another font, set
`icons = "never"` or pass `--icons=never`.

## Usage

```sh
elx                     # grid, like ls
elx -l                  # long view with git status
elx -T                  # tree; -L 2 limits the depth
elx -lT                 # tree with metadata columns
elx -a                  # dotfiles too; -u shows everything (no filtering at all)
elx -T --changed        # what changed in this repository
elx --only '*.rs' -T    # only Rust files, with the directories leading to them
elx -T --newer 2d       # what was modified in the last two days
elx -t                  # newest first; -S largest first; -r reverses
elx -R                  # recursive, one section per directory like ls -R
elx -ld */              # the directories themselves, not their contents
elx src/*.rs Cargo.toml # several paths: files first, then each directory
```

`elx --help` lists every flag; `man elx` after `make install`.

### Not quite `ls`

elx follows `ls` where it can (several paths, `-a -A -d -R -l -1 -F -t -S -r -h`, `--color=WHEN`,
error messages, exit codes), but some short flags mean something else on purpose:

| Flag | elx | GNU `ls` |
|---|---|---|
| `-T` | tree view | tab size |
| `-L N` | tree depth | follow symlinks |
| `-u` | show everything, no filtering | sort by access time |
| `-G` | show gitignored entries | no group column |
| `-D` | directories only | Emacs dired output |
| `-o` | octal permissions | long view without group |

So `alias ls=elx` works for everyday use, but scripts should keep calling `ls`.

## Configuration

```sh
elx --init-config     # writes ~/.config/elx/config.toml with every option, commented
elx --print-config -T # the settings a command line ends up with
```

A taste of what the config can do:

```toml
git_ignore = "dim"            # "hide", "dim" or "show"
ignore = ["*.tmp", "!keep.tmp"]

[long]
columns = ["git", "permissions", "size", "date", "name"]
group_dirs = "mixed"          # mode keys work in [long] too

[all]                         # only with -a
classify = true

[tree]                        # only with -T
collapse = ["target", "node_modules", "dist"]
depth = 3                     # [tree.sort] and [tree.hyperlinks] work too
```

Layers apply in this order, later ones win: config → `[long]` → `[all]` → `[tree]` →
`[when_not_tty]` (output piped or redirected) → command-line flags.
Environment variables work too: `ELX_ICONS=never`, `ELX_LONG__HEADERS=false`.

A typo or an option from a newer version does not throw your config away: elx reports the
offending key on stderr, ignores just that key and applies the rest.

Colors and icons are themeable: `[theme.colors]`/`[theme.icons]` in the config, or a theme file (`~/.config/elx/theme.toml`,
or `--theme NAME` from `~/.config/elx/themes/`); `elx --print-theme` prints a complete one to
start from. `[theme] ls_colors = true` takes the colors from `LS_COLORS` (dircolors) as a base.

Colors follow `--color=auto|always|never`, `NO_COLOR` and `TERM` (unset or `dumb` means no colors); hyperlinks (clickable
names in terminals that support OSC 8) can be limited by entry type in `[hyperlinks]`.

## Documentation

- [docs/config.md](docs/config.md): configuration guide: how settings combine, recipes, filters, themes and icons.
- [SPEC.md](SPEC.md): the full behaviour, flag by flag and key by key.
- [CHANGELOG.md](CHANGELOG.md): release notes, also on the GitHub releases page.

## License

MIT, see [LICENSE](LICENSE). The crates compiled into the binary and their licenses are listed in
[THIRD-PARTY-LICENSES.html](THIRD-PARTY-LICENSES.html).
