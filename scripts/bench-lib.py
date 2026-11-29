#!/usr/bin/env python3
"""Helpers for scripts/bench: deterministic fixtures and the markdown report.

Usage:
  bench-lib.py fixtures DIR     create the fixture trees under DIR (removed first)
  bench-lib.py report BENCH     write BENCH/RESULTS.md from BENCH/results/*/
"""
import json
import os
import random
import shutil
import statistics
import subprocess
import sys
from pathlib import Path

EXTS = ["rs", "toml", "md", "txt", "py", "js", "json", "png", "jpg", "tar.gz", "sh", "c", "h",
        "lock", "log", "yml", "html", "css", "go", ""]
WORDS = ["alpha", "beta", "config", "main", "util", "test", "data", "README", "build", "index",
         "core", "Module", "helper", "image", "report", "v2", "v10", "server", "client", "lib"]
# Two years of mtimes, so the date column has both "Mon dd hh:mm" and "Mon dd  yyyy" forms.
EPOCH = 1_700_000_000
BASELINE = "script (baseline)"


def name(rng, i):
    ext = rng.choice(EXTS)
    base = f"{rng.choice(WORDS)}_{i}"
    if rng.random() < 0.03:
        base = "." + base
    return f"{base}.{ext}" if ext else base


def make_file(rng, path):
    with open(path, "wb"):
        pass
    size = int(rng.paretovariate(1.2) * 200)
    if size:
        os.truncate(path, min(size, 50_000_000))  # sparse: costs no disk
    if rng.random() < 0.05:
        os.chmod(path, 0o755)
    t = EPOCH + rng.randrange(0, 2 * 365 * 86400)
    os.utime(path, (t, t))


def fill_dir(rng, d, files, start=0):
    d.mkdir(parents=True, exist_ok=True)
    made = []
    for i in range(start, start + files):
        p = d / name(rng, i)
        make_file(rng, p)
        made.append(p)
    # A few symlinks, the first one broken.
    for j, target in enumerate(made[: max(1, files // 50)]):
        link = d / f"link_{start + j}"
        if not link.exists():
            os.symlink(target.name if j else "missing-target", link)
    return made


def flat(root, n, seed):
    rng = random.Random(seed)
    fill_dir(rng, root, n)
    for i in range(n // 100):
        (root / f"dir_{i}").mkdir()


def tree_wide(root, dirs, files, seed):
    rng = random.Random(seed)
    for i in range(dirs):
        fill_dir(rng, root / f"pkg_{i // 20}" / f"mod_{i}", files, i * files)


def tree_deep(root, branch, depth, files, seed):
    rng = random.Random(seed)
    counter = [0]

    def rec(d, level):
        fill_dir(rng, d, files, counter[0])
        counter[0] += files
        if level < depth:
            for b in range(branch):
                rec(d / f"level{level}_{b}", level + 1)

    rec(root, 0)


def git(repo, *args):
    env = {"PATH": os.environ.get("PATH", "/usr/bin"), "HOME": str(repo),
           "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": "/dev/null",
           "GIT_AUTHOR_NAME": "bench", "GIT_AUTHOR_EMAIL": "bench@example.invalid",
           "GIT_COMMITTER_NAME": "bench", "GIT_COMMITTER_EMAIL": "bench@example.invalid",
           "GIT_AUTHOR_DATE": "2025-01-01T00:00:00Z", "GIT_COMMITTER_DATE": "2025-01-01T00:00:00Z"}
    subprocess.run(["git", *args], cwd=repo, env=env, check=True, stdout=subprocess.DEVNULL)


def git_repo(root, seed):
    rng = random.Random(seed)
    made = []
    for i in range(150):
        made += fill_dir(rng, root / f"src_{i // 15}" / f"part_{i}", 200, i * 200)
    made += fill_dir(rng, root, 40, 100_000)
    (root / ".gitignore").write_text("target/\nnode_modules/\n*.log\n")
    git(root, "init", "-q")
    git(root, "add", "-A")
    git(root, "commit", "-q", "-m", "fixture")
    # Ignored trees, modified and untracked files: what a real working copy has.
    tree_wide(root / "target", 50, 100, seed + 1)
    tree_wide(root / "node_modules", 50, 100, seed + 2)
    regular = [p for p in made if p.is_file() and not p.is_symlink()]
    for p in rng.sample(regular, 300):
        with open(p, "ab") as f:
            f.write(b"changed\n")
    fill_dir(rng, root / "untracked", 300, 200_000)


def fixtures(out):
    out = Path(out)
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    steps = [
        ("flat-1k", lambda p: flat(p, 1_000, 1)),
        ("flat-100k", lambda p: flat(p, 100_000, 2)),
        ("tree-wide", lambda p: tree_wide(p, 200, 500, 3)),  # 100k files in 200 dirs
        ("tree-deep", lambda p: tree_deep(p, 4, 6, 5, 4)),   # 5461 dirs, 5 files each
        ("git-repo", lambda p: git_repo(p, 5)),
    ]
    for label, make in steps:
        print(f"fixture {label}", file=sys.stderr)
        make(out / label)
    print(f"fixtures in {out}", file=sys.stderr)


def fmt_ms(v):
    return f"{v * 1000:.1f}" if v < 10 else f"{v:.1f} s"


def stats(r):
    """One hyperfine result, schema 1 (hyperfine 1.x) or 2 (2.x), as plain numbers."""
    if "measurements" in r:
        ms = [m for m in r["measurements"] if m.get("exit_code", 0) == 0] or r["measurements"]
        times = [m["time_wall_clock"]["value"] for m in ms]
        cpu = [m["time_cpu"]["value"] for m in ms if "time_cpu" in m]
        mem = [m["memory_peak_resident"]["value"] for m in ms if "memory_peak_resident" in m]
        label = r.get("name") or r["command"]
    else:
        times = r["times"]
        cpu = [u + s for u, s in zip(r.get("user_times") or [], r.get("system_times") or [])]
        if not cpu and "user" in r:
            cpu = [r["user"] + r["system"]]
        # hyperfine 1.x takes it from RUSAGE_CHILDREN, the maximum over every child so far:
        # later commands inherit the earlier ones' peak. Not usable.
        mem = []
        label = r["command"]
    mean = statistics.fmean(times)
    return {
        "tool": label, "mean": mean, "min": min(times), "max": max(times), "runs": len(times),
        "stddev": statistics.stdev(times) if len(times) > 1 else 0.0,
        "cpu": statistics.fmean(cpu) if cpu else None,
        "mem": max(mem) if mem else None,
    }


def load(bench):
    rows, metas = [], {}
    for sysdir in sorted(p for p in (bench / "results").iterdir() if p.is_dir()):
        meta = sysdir / "meta.txt"
        metas[sysdir.name] = meta.read_text().strip() if meta.exists() else ""
        groups = {}
        for f in sorted(sysdir.glob("*.json")):
            groups.setdefault(f.stem.split("+")[0], []).append(f)
        for scenario, files in groups.items():
            data = [stats(r) for f in files for r in json.loads(f.read_text())["results"]]
            lines = {}
            lf = sysdir / f"{scenario}.lines"
            if lf.exists():
                for line in lf.read_text().splitlines():
                    label, _, count = line.rpartition("\t")
                    lines[label] = count
            # pty scenarios: the cost of starting script itself is taken off every other row.
            base = next((r for r in data if r["tool"] == BASELINE), None)
            for r in data:
                if base and r is not base:
                    for k in ("mean", "min", "max"):
                        r[k] = max(r[k] - base[k if k == "mean" else "mean"], 0.0)
                    if r["cpu"] is not None and base["cpu"] is not None:
                        r["cpu"] = max(r["cpu"] - base["cpu"], 0.0)
            best = min((r["mean"] for r in data if r["tool"] != BASELINE), default=1.0)
            # Under 1 ms (a pty row after subtracting script's own time) a ratio is only noise.
            for r in data:
                r.update(scenario=scenario, system=sysdir.name, lines=lines.get(r["tool"], "?"),
                         rel=None if r["tool"] == BASELINE or best < 0.001 else r["mean"] / best)
                rows.append(r)
    return rows, metas


INTRO = """# elx benchmarks

Generated by §scripts/bench report§ from §results/*/§ (hyperfine JSON). Times are wall-clock
milliseconds (§-N§, no shell), warm cache unless the system name says §cold§, output to
/dev/null. §×§ is the ratio to the fastest tool in the same scenario on the same system;
§lines§ is the output line count, a check that the tools listed the same thing.

- Plain scenarios (§grid§, §long§, §long-all§, §tree§, §long-tree§): colors and icons forced
  on (§ls§ has no icons), git off, elx's collapsing off. No user configs (empty
  §XDG_CONFIG_HOME§; elx gets only §[when_not_tty] one_per_line = false§ for the grid).
- §*-git§: git on where the tool has it (§eza --git§, §lsd --git§, elx's default).
  §elx (defaults)§ is plain §elx -T§: gitignored entries dimmed, §target§/§node_modules§ collapsed.
- In containers the git index's cached stat data (owner, device) does not match the files, so
  git status re-reads every tracked file: container §*-git§ rows are the worst case (as right
  after a checkout), host rows the usual one.
- §pty-*§: each tool with its own defaults on a pseudo-terminal (§script -qec§); the time of
  §script -qec true§ (row §script (baseline)§) is subtracted from the others. Where Nerd
  Fonts are installed elx also pays its font scan there (§icons = "auto"§); containers have none.
- §lsd§ prints one name per line when piped, so its §grid§ rows are not a grid.
  §ls -R§/§ls -lR§ are not tree views; they show the cost of reading the same directories.
""".replace("§", chr(96))


def report(bench):
    bench = Path(bench)
    rows, metas = load(bench)
    out = [INTRO, "## Systems", ""]
    fence = chr(96) * 3
    for name, meta in metas.items():
        out += [f"### {name}", "", fence, meta, fence, ""]
    scenarios = sorted({r["scenario"] for r in rows}, key=lambda s: (s.startswith("pty"), s))
    sysnames = list(metas)

    def rel(r):
        return "" if r["rel"] is None else f" (×{r['rel']:.2f})"

    out += ["## Summary: mean ms (× fastest)", "",
            "| scenario | tool | " + " | ".join(sysnames) + " |",
            "|---|---|" + "---:|" * len(sysnames)]
    for sc in scenarios:
        tools = []
        for r in rows:
            if r["scenario"] == sc and r["tool"] not in tools:
                tools.append(r["tool"])
        for t in tools:
            cells = []
            for s in sysnames:
                m = [r for r in rows if r["scenario"] == sc and r["tool"] == t and r["system"] == s]
                cells.append(fmt_ms(m[0]["mean"]) + rel(m[0]) if m else "–")
            out.append(f"| {sc} | {t} | " + " | ".join(cells) + " |")
    out += ["", "## Full results", "",
            "| scenario | system | tool | mean | ± σ | min | max | cpu | peak RSS | runs | × | lines |",
            "|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|"]
    for sc in scenarios:
        for r in sorted((r for r in rows if r["scenario"] == sc),
                        key=lambda r: (r["system"], r["mean"])):
            x = "" if r["rel"] is None else f"{r['rel']:.2f}"
            cpu = "" if r["cpu"] is None else fmt_ms(r["cpu"])
            mem = "" if r["mem"] is None else f"{r['mem'] / 2**20:.1f} MiB"
            out.append(f"| {sc} | {r['system']} | {r['tool']} | {fmt_ms(r['mean'])} | "
                       f"{fmt_ms(r['stddev'])} | {fmt_ms(r['min'])} | {fmt_ms(r['max'])} | "
                       f"{cpu} | {mem} | {r['runs']} | {x} | {r['lines']} |")
    (bench / "RESULTS.md").write_text("\n".join(out) + "\n")
    print(bench / "RESULTS.md")


def main():
    if len(sys.argv) > 1 and sys.argv[1] in ("-h", "--help"):
        print(__doc__.strip())
        return
    if len(sys.argv) != 3 or sys.argv[1] not in ("fixtures", "report"):
        print(__doc__.strip(), file=sys.stderr)
        sys.exit(2)
    {"fixtures": fixtures, "report": report}[sys.argv[1]](sys.argv[2])


if __name__ == "__main__":
    main()
