# TODO

Done items are removed; the history is in `git log` and `CHANGELOG.md`.
One commit per item (two small related ones may share).

## Next

- [ ] User guide to the config as a `.md` document: how to read, write and debug a config without reading SPEC — layers and precedence, mode sections, filters and profiles, env vars, `--print-config`; themes: theme files, `--theme`/`--no-theme`, style syntax, roles, icons, `--print-theme` as a starting point. Worked examples.

## Later

### Features
- [ ] `LS_COLORS` as an opt-in theme layer (`[theme] ls_colors = true`, off by default so dircolors users see no change): map `di ln ex pi so bd cd or` and `*.ext` to roles, ignore the rest (`ow tw su sg ca ...`); needs an SGR parser (`01;38;5;208`, `38;2;r;g;b`).
- [ ] Directory size (du-style) in long view, opt-in (`--total-size`), since it walks the whole subtree.
- [ ] Exact byte sizes in `-l` (option).
- [ ] Locale-aware month names (now always English `%b`).
- [ ] Non-UTF-8 names are shown lossily (`bad�name`); escape them like ls (`'bad'$'\377''name'`).

### Code and build
- [ ] Linux only: say so plainly or remove the fake `cfg(unix)` guards (unix traits are imported unconditionally anyway).
- [ ] Fewer allocations when formatting long/tree rows: ~10 µs of own time per line (`elx -Tla -u` on 223k entries: ~2.2 s user to /dev/null), from `format!`/`to_string` per cell and per painted span. Profile first (`perf`).
- [ ] Release profile: consider `lto = "thin"` (binary is ~10 MB, mostly gix).
- [ ] CI: tests on push/PR; prebuilt binaries for an `elx-bin` AUR package.
