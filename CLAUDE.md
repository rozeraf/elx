# elx

Personal `ls` replacement in Rust: grid, long (`-l`) and tree (`-T`) views, git status via `gix`,
filtering via `ignore`, layered config via `figment`.

## Language
- Talk to the user in Russian.
- Everything inside files is English: code, comments, CLI help, error messages, docs.
  Some existing comments are in Russian; leave them unless you are editing that code anyway.

## Commands
- `cargo build` / `cargo test` / `cargo clippy`
- `make install`: release build into `~/.local/bin/elx` plus man page and shell completions under `~/.local/share`; `PREFIX=/usr DESTDIR=...` for packaging.
- `make changelog`: regenerate `CHANGELOG.md` (needs `git-cliff`).
- Manual check: `./target/debug/elx -l`, `-T --depth 2`, `--no-color --no-icons` (no TTY changes the defaults, see `[when_not_tty]`).
- Integration tests are in `tests/` (one file per topic: `git_status.rs`, `filtering.rs`, `multiple_paths.rs`, ...); unit tests sit next to the code.
- `cargo fmt --check` and `cargo clippy --all-targets` are clean; keep them that way.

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
4. Changelog: `make changelog TAG=vX.Y.Z`, check the new section.
5. Commit `chore: release X.Y.Z` (Cargo.toml, Cargo.lock, CHANGELOG.md).
6. Merge: `git switch main && git merge --ff-only dev`.
7. Tag: `git tag -s -u 8180ACCD03D345F7681D2D37DDCE5997AEB9743D -m "elx X.Y.Z" vX.Y.Z` (signed; `update.sh` verifies tags).
8. Push: `git push origin dev main vX.Y.Z`. The tag runs `.github/workflows/release.yml`: a GitHub release with notes from `git-cliff --latest`; check it succeeded (`gh run list`).
9. Package: with `main` still checked out (it archives HEAD), `cd ~/projects && ./update.sh raf elx build < /dev/null`, then `publish`. PKGBUILD lives in `~/projects/elx-package/`.
10. `git switch dev`. Installing the package needs sudo: give the user `sudo pacman -Syu elx`.

## Architecture
- `src/cli.rs`: clap definitions. Short flags in use: `l a A d R h T F G 1 o t S X v U r u D L` (`-h` is a no-op, help is `--help` only).
- `src/config.rs`: `Config` + `get_default_config_template()` (the `--init-config` output).
- `src/display/mod.rs`: `DisplayOptions::build` merges config → `[all]` → `[tree]` → `when_not_tty` → CLI flags (unit-tested there, `is_tty` passed in). Put new override logic here.
- `src/fs/walker.rs`: one parallel `WalkBuilder` (`build_parallel`) over the whole tree; threads send entries over a channel and the tree is rebuilt from their parents (order is restored later by sorting, or by `read_dir` order for `--sort none`). Git context (status map, "inside ignored dir", nested repos) is cached per directory per thread. `ignore` patterns go through `filter_entry`, `collapse` and gitignore-hiding through `WalkState::Skip`; none apply to the listed root. Hidden-entry counting is a separate multi-threaded `read_dir` pass.
- `src/sort.rs`: all sorting. The walker does not sort.
- `src/git.rs`: status map keyed by canonical absolute path.
- `src/theme/`: `colors.rs` (`Role` + `ROLES`: the one table behind built-in styles, config keys and the template), `style.rs` (git color syntax), `icons.rs` (sorted built-in tables, Nerd Fonts v3; glyph names can be checked against an installed Nerd Font's `post` table), `mod.rs` (`Kind`, theme file layering).

## Gotchas
- Config structs use `#[serde(deny_unknown_fields)]`. A removed or renamed field breaks existing user configs
  (`Config::load` prints an error and falls back to defaults). When changing config fields, update the template
  in `config.rs` and the README examples in the same change.
- Config sources: `~/.config/elx/config.toml` then `ELX_*` env vars, then CLI flags.
- `rtk` rewrites shell commands and can trim output (`git show`, `git diff`). Use `rtk proxy <cmd>` when you need exact file content.

## Project constraints
- Linux only, Nerd Fonts assumed installed.
- Correctness first, performance second.
- Architectural changes are discussed with the user first, not done on the fly.
- Behaviour references: eza, lsd, GNU coreutils `ls.c` (look up specific parts, don't port wholesale).

## Context files
- `SPEC.md`: full behaviour specification; update it together with any user-visible change.
- `todo.md`: task checklist.
- `CLAUDE.md` and `todo.md` are `export-ignore` (`.gitattributes`): not in release archives.
