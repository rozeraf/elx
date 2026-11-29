# elx

`ls` replacement in Rust: grid, long (`-l`) and tree (`-T`) views, git status via `gix`,
filtering via `ignore`, layered config via `figment`.

## Language
- Talk to the user in Russian.
- Everything inside files is English: code, comments, CLI help, error messages, docs.
  Some existing comments are in Russian; leave them unless you are editing that code anyway.

## Commands
- `cargo build` / `cargo test` / `cargo clippy`
- `make install`: release build into `~/.local/bin/elx` plus man page and shell completions under `~/.local/share`; `PREFIX=/usr DESTDIR=...` for packaging.
- `make changelog`: regenerate `CHANGELOG.md` (needs `git-cliff`).
- `make dist`: `dist/elx-X.Y.Z-x86_64-unknown-linux-gnu.tar.gz` (stripped binary, man page, completions, licenses, README) plus `.b2`/`.sha256`; the release workflow runs it, and `elx-bin` will install from that asset.
- `make licenses`: regenerate `THIRD-PARTY-LICENSES.html` from `Cargo.lock` (needs `cargo-about`; config in `about.toml`, template `about.hbs`). The PKGBUILD installs it next to `LICENSE`.
- Manual check: `./target/debug/elx -l`, `-T --depth 2`, `--no-color --no-icons` (no TTY changes the defaults, see `[when_not_tty]`). `--print-config` and `--print-theme` show what a command line ends up with.
- Isolated config for manual checks: `XDG_CONFIG_HOME=<absolute path>` (the `dirs` crate ignores a relative one and falls back to the real `~/.config`).
- Integration tests are in `tests/` (one file per topic: `git_status.rs`, `filtering.rs`, `theme.rs`, `print_config.rs`, ...); unit tests sit next to the code.
- `cargo fmt --check` and `cargo clippy --all-targets` are clean; keep them that way.

## Scripts
- `scripts/test-as-root [FILTER]`: runs the test binaries as uid 0 in rootless podman (image `elx-test-root` = archlinux:base-devel + git, built on first use), for the code paths only root takes.
- `scripts/bench COMMAND` (`fixtures`, `build-elx`, `run`, `containers`, `report`, `all`): hyperfine benchmarks against ls, eza and lsd on the host and in podman (arch, debian12, ubuntu2404, fedora, arch on tmpfs); fixtures, results and `RESULTS.md` under `.scratch/bench/`. `scripts/bench-lib.py` generates the fixtures and the report.

## Git workflow
- `main` = latest release, tagged `vX.Y.Z`. `dev` = integration branch; all work happens there (or in a feature branch off it).
- Conventional Commits. Commit on your own after each verified, logically complete step: one commit per fix or feature (two small related ones may share a commit).
- `CHANGELOG.md` is generated (`cliff.toml`); don't edit it by hand, fix commit messages instead.

### dev vs main: the user decides
- Changes stay in `dev` until the user explicitly asks for a release ("выпусти", "релиз X.Y.Z", "merge в main").
  Never merge into `main`, tag, push or publish the package on your own, even when the work looks finished.
- Without a release request, the work ends with commits in `dev` (push `dev` only if asked). Say what is unreleased.
- Version number: the one the user names. If they don't, propose one by SemVer (fix → patch; new behaviour or config change → minor, pre-1.0) and ask.

### Release pipeline (once the user asked for it), in this order
1. Changes committed in `dev`.
2. Tests: `cargo test`, `cargo clippy --all-targets`, `cargo fmt --check` all clean; stop on any failure.
3. Version: bump `version` in `Cargo.toml`, `cargo build` to update `Cargo.lock`.
4. Changelog: `make changelog TAG=vX.Y.Z`, check the new section. Licenses: `make licenses` (dependencies may have changed).
5. Commit `chore: release X.Y.Z` (Cargo.toml, Cargo.lock, CHANGELOG.md, THIRD-PARTY-LICENSES.html).
6. Merge: `git switch main && git merge --ff-only dev`.
7. Tag: `git tag -s -u 8180ACCD03D345F7681D2D37DDCE5997AEB9743D -m "elx X.Y.Z" vX.Y.Z` (signed; `update.sh` verifies tags).
8. Push: `git push origin dev main vX.Y.Z`. The tag runs `.github/workflows/release.yml`: a read-only `build` job (ubuntu-22.04 for an older glibc: tag vs `Cargo.toml`, tests, `make dist`) and a `release` job (the only one with write access: notes from `git-cliff --latest`, GitHub release with the tarball + checksums). Check it succeeded (`gh run list`). `make dist` is reproducible, so a re-run uploads the same checksums. `.github/workflows/ci.yml` runs fmt, clippy `-D warnings`, tests, `make dist` and an MSRV (1.88) build on pushes to `main` and on PRs. Third-party actions in release.yml are pinned by commit; Dependabot proposes updates monthly.
9. Package: with `main` still checked out (it archives HEAD), `cd ~/projects && ./update.sh raf elx build < /dev/null`, then `publish`. PKGBUILD lives in `~/projects/elx-package/`.
10. `git switch dev`. Installing the package needs sudo: give the user `sudo pacman -Syu elx`.
11. AUR: two git repos, each pushed by the user (the AUR ssh key has a passphrase).
    - `elx` in `~/projects/elx-package/aur` (builds from the GitHub tag tarball): bump `pkgver`, `updpkgsums`, `makepkg --printsrcinfo > .SRCINFO`, test with `makepkg --cleanbuild`, commit `elx X.Y.Z-1`.
    - `elx-bin` in `~/projects/elx-package/aur-bin` (installs the release asset; needs the release workflow to have finished): bump `pkgver`, set `b2sums` to the release's `.b2` asset (or `updpkgsums`), `.SRCINFO`, `makepkg -f`, commit `elx-bin X.Y.Z-1`.
    - Then tell the user to `git push` in both.

## Architecture
- `src/cli.rs`: clap definitions. Short flags in use: `l a A d R h T F G 1 o t S X v U r u D L` (`-h` is a no-op, help is `--help` only).
- `src/config.rs`: `Config` + `get_default_config_template()` (the `--init-config` output: the static `TEMPLATE` plus the `[theme]` sections generated from the theme tables). `extract_lenient` drops bad keys one by one; config and theme files both load through it.
- `src/display/mod.rs`: `DisplayOptions::build` merges config → `[long]` → `[all]` → `[tree]` → `[when_not_tty]` → CLI flags (unit-tested there, `is_tty` passed in); mode sections also carry `depth`, `[<mode>.hyperlinks]` and `[<mode>.sort]`, so `DisplayOptions.sort` holds the layered sort config. Put new override logic here.
- `src/main.rs`: `--filter` profiles are expanded into `--only`/`--ignore` before anything else reads them (`apply_filter_profiles`).
- `src/fs/filter.rs`: post-filters after the walk (`--changed`, `--only`, `-D`, `--files-only`, size and time bounds); directories with read children are kept when a child is.
- `src/fs/walker.rs`: one parallel `WalkBuilder` (`build_parallel`) over the whole tree; threads send entries over a channel and the tree is rebuilt from their parents (order is restored later by sorting, or by `read_dir` order for `--sort none`). Git context (status map, "inside ignored dir", nested repos) is cached per directory per thread. `ignore` patterns go through `filter_entry`, `collapse` and gitignore-hiding through `WalkState::Skip`; none apply to the listed root. Hidden-entry counting is a separate multi-threaded `read_dir` pass.
- `src/sort.rs`: all sorting. The walker does not sort.
- `src/git.rs`: status map keyed by canonical absolute path.
- `src/theme/`: `colors.rs` (`Role` + `ROLES`: the one table behind built-in styles, config keys, the template and `--print-theme`), `style.rs` (git color syntax, `overlay`, `Painted`: elx writes its own compact SGR), `icons.rs` (sorted built-in tables, Nerd Fonts v3; glyph names can be checked against an installed Nerd Font's `post` table), `mod.rs` (`Kind`, theme layering: built-in → theme file → `[theme]` keys → `--theme`).

## Gotchas
- Config structs use `#[serde(deny_unknown_fields)]`. A removed or renamed field is reported as an unknown key in
  existing user configs and its value is lost (the rest still loads). When changing config fields, update the template
  in `config.rs` and the README examples in the same change.
- Theme tables (`[theme.colors]`, `[theme.icons]`) are untyped maps checked by the theme, not by serde: a new color role
  is an enum variant plus a `ROLES` line; the template and `--print-theme` follow from the table.
- Styled output goes through `Palette::paint` / `Painted`, not crossterm's `Stylize`/`StyledContent` (those write longer
  sequences). When a change should not alter what the terminal shows, compare rendered styles per character, not bytes.
- Config sources: `~/.config/elx/config.toml` then `ELX_*` env vars, then CLI flags. Themes: `~/.config/elx/theme.toml` or
  `themes/NAME.toml` next to it (`[theme] file`, `--theme`).
- `rtk` rewrites shell commands and can trim output (`git show`, `git diff`, `find`). Use `rtk proxy <cmd>` when you need exact file content.
- In the user's shell `ls` is an alias for `elx` (`ls -d` is elx's `-d`); use `command ls` / `command find` in scripts.

## Project constraints
- Linux only, Nerd Fonts assumed installed.
- Correctness first, performance second.
- Architectural changes are discussed with the user first, not done on the fly.
- Behaviour references: eza, lsd, GNU coreutils `ls.c` (look up specific parts, don't port wholesale).

## Context files
- `SPEC.md`: full behaviour specification; update it together with any user-visible change.
- `docs/config.md`: user guide to the config and themes; update it when config keys, layering or theme behaviour change. Its TOML examples must load without warnings.
- `todo.md`: task checklist.
- `CLAUDE.md` and `todo.md` are `export-ignore` (`.gitattributes`): not in release archives.
