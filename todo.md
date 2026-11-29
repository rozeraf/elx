# TODO

Done items are removed; the history is in `git log` and `CHANGELOG.md`.
One commit per item (two small related ones may share).

## Next

- [ ] User guide to the config as a `.md` document: how to read, write and debug a config without reading SPEC — layers and precedence, mode sections, filters and profiles, env vars, `--print-config`; themes: theme files, `--theme`/`--no-theme`, style syntax, roles, icons, `--print-theme` as a starting point. Worked examples.

## Later

### Features
- [ ] Locale-aware month names (now always English `%b`).

### Code and build
- [ ] Linux only: say so plainly or remove the fake `cfg(unix)` guards (unix traits are imported unconditionally anyway).
- [ ] Fewer allocations when formatting long/tree rows: ~10 µs of own time per line (`elx -Tla -u` on 223k entries: ~2.2 s user to /dev/null), from `format!`/`to_string` per cell and per painted span. Profile first (`perf`).
- [ ] Release profile: consider `lto = "thin"` (binary is ~10 MB, mostly gix).
- [ ] AUR `elx-bin`: PKGBUILD installing the release asset `elx-X.Y.Z-x86_64-unknown-linux-gnu.tar.gz` (checksum from its `.b2` asset), `provides=(elx)`, `conflicts=(elx)`; after the first release that has the asset (0.4.0).
