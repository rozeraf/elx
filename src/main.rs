mod cli;
mod config;
mod display;
mod fs;
mod git;
mod sort;
mod theme;

use anyhow::Result;
use clap::Parser;
use cli::Cli;
use config::Config;
use display::DisplayOptions;
use display::get_terminal_width;
use display::grid::{GridEntry, GridOptions, render};
use display::long::LongView;
use fs::filter::EntryFilter;
use fs::walker::{HiddenCounts, WalkOptions, Walker};
use sort::{SortOptions, sort_entries};
use std::io::Write;
use theme::Theme;

const MAN_EXTRA: &str = r#".SH ENVIRONMENT
.TP
\fBELX_\fR\fIKEY\fR
Any config key, with \fB__\fR between nested keys: \fBELX_ICONS=never\fR, \fBELX_LONG__HEADERS=false\fR. Values are TOML values, so a list keeps its brackets: \fBELX_IGNORE='["*.log"]'\fR.
.TP
\fBNO_COLOR\fR
Set and not empty: no colors, unless \fB\-\-color=always\fR.
.TP
\fBTERM\fR
Unset, empty or \fBdumb\fR: no automatic colors, icons or hyperlinks.
.TP
\fBLS_COLORS\fR
Used as a theme layer only with \fB[theme] ls_colors = true\fR.
.TP
\fBXDG_CONFIG_HOME\fR, \fBHOME\fR
Where the config directory is. Without either (and without a passwd entry) no config file is read.
.SH FILES
.TP
\fI$XDG_CONFIG_HOME/elx/config.toml\fR
The config, usually \fI~/.config/elx/config.toml\fR; \fBelx \-\-init\-config\fR writes one with every key, commented.
.TP
\fI~/.config/elx/theme.toml\fR
The theme, used when it exists; \fBelx \-\-print\-theme\fR prints one to start from.
.TP
\fI~/.config/elx/themes/NAME.toml\fR
Themes for \fB\-\-theme NAME\fR and \fB[theme] file\fR.
.TP
\fI.elxignore\fR
Ignore patterns for a directory and everything below it, like \fI.gitignore\fR, also outside git repositories.
.SH SEE ALSO
\fBls\fR(1), \fBdircolors\fR(1); the configuration guide (docs/config.md) and SPEC.md shipped with elx.
"#;

fn main() {
    if let Err(err) = run() {
        eprintln!(
            "elx: {}",
            display::formatter::escape_terminal_text(&format!("{err:#}"))
        );
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    // Rust ignores SIGPIPE, so `elx | head` would panic in println!. Die quietly like ls instead.
    // SAFETY: called before any other thread exists; SIG_DFL is a valid handler.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }

    let mut args = Cli::parse();
    if args.man {
        // clap's sections, with ENVIRONMENT, FILES and SEE ALSO before VERSION, where man pages
        // have them.
        let man = clap_mangen::Man::new(<Cli as clap::CommandFactory>::command());
        let out = &mut std::io::stdout();
        man.render_title(out)?;
        man.render_name_section(out)?;
        man.render_synopsis_section(out)?;
        man.render_description_section(out)?;
        man.render_options_section(out)?;
        out.write_all(MAN_EXTRA.as_bytes())?;
        man.render_version_section(out)?;
        return Ok(());
    }
    if let Some(shell) = args.completions {
        clap_complete::generate(
            shell,
            &mut <Cli as clap::CommandFactory>::command(),
            "elx",
            &mut std::io::stdout(),
        );
        return Ok(());
    }
    if args.depth.is_some() {
        args.tree = true;
    }

    let config = Config::load();

    if args.init_config {
        let Some(config_path) = Config::get_config_path() else {
            anyhow::bail!("no config directory: neither XDG_CONFIG_HOME nor HOME is set");
        };
        let shown = display::formatter::escape_terminal_os(config_path.as_os_str());
        if let Some(parent) = config_path.parent() {
            std::fs::create_dir_all(parent).map_err(|err| {
                anyhow::anyhow!(
                    "cannot create directory '{}': {}",
                    display::formatter::escape_terminal_os(parent.as_os_str()),
                    fs::walker::io_message(&err)
                )
            })?;
        }
        // create_new: never follows a symlink at the path (dangling or not) and never replaces a
        // file that appeared since; either is "already exists".
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&config_path)
            .map_err(|err| match err.kind() {
                std::io::ErrorKind::AlreadyExists => {
                    anyhow::anyhow!("configuration already exists at '{shown}'")
                }
                _ => anyhow::anyhow!("cannot create '{shown}': {}", fs::walker::io_message(&err)),
            })?;
        file.write_all(Config::get_default_config_template().as_bytes())
            .map_err(|err| {
                anyhow::anyhow!("cannot write '{shown}': {}", fs::walker::io_message(&err))
            })?;
        println!(
            "Default configuration written to: {}",
            display::formatter::escape_terminal_os(config_path.as_os_str())
        );
        return Ok(());
    }

    if let Err(message) = apply_filter_profiles(&mut args, &config) {
        <Cli as clap::CommandFactory>::command()
            .error(clap::error::ErrorKind::InvalidValue, message)
            .exit();
    }
    let theme = match Theme::load(&config.theme, args.theme.as_deref(), args.no_theme) {
        Ok(theme) => theme,
        Err(message) => <Cli as clap::CommandFactory>::command()
            .error(clap::error::ErrorKind::InvalidValue, message)
            .exit(),
    };
    if args.print_theme {
        print!(
            "# The theme in effect: {}. Save it as ~/.config/elx/theme.toml to edit it.\n{}",
            display::formatter::escape_terminal_text(&theme.source),
            theme.to_toml()
        );
        return Ok(());
    }
    let options = DisplayOptions::new(&config, &args);
    if args.changed && !options.git_status {
        <Cli as clap::CommandFactory>::command()
            .error(
                clap::error::ErrorKind::ArgumentConflict,
                "--changed needs git status, which is off (--no-git or git = false in the config)",
            )
            .exit();
    }
    if args.print_config {
        print!(
            "{}",
            effective_config(
                &options,
                &build_sort_options(&args, &options),
                &args,
                &display::formatter::escape_terminal_text(&theme.source)
            )
        );
        return Ok(());
    }
    let sort_opts = build_sort_options(&args, &options);
    // One for the whole run: it caches passwd/group lookups across all sections (-lR, operands).
    let formatter = display::ColumnFormatter::new(&theme, &options);

    // Like ls: file operands first as one list, then each directory under a "path:" header.
    let mut errors = 0;
    let mut files = Vec::new();
    let mut dirs = Vec::new();
    for path in args.paths.iter().map(std::path::PathBuf::from) {
        // The real reason, like ls: not only "No such file", also "Permission denied" or
        // "Not a directory" (`elx file.txt/`).
        if let Err(err) = std::fs::symlink_metadata(&path) {
            eprintln!(
                "elx: cannot access '{}': {}",
                display::formatter::escape_terminal_os(path.as_os_str()),
                fs::walker::io_message(&err)
            );
            errors += 1;
            continue;
        }
        match fs::entry::Entry::from_path(path.clone()) {
            // Operands sort by the path as given, like ls (elx z/a b lists b first).
            // Like ls: -l and -F show a symlink operand itself; otherwise a link to a directory
            // lists that directory. A tree always follows it, like tree(1).
            Ok(mut entry)
                if path.is_dir()
                    && !args.directory
                    && (args.tree
                        || !(args.long || args.classify)
                        || !entry.metadata.file_type().is_symlink()) =>
            {
                entry.name = path.to_string_lossy().into_owned();
                entry.raw_name = path.clone().into_os_string();
                dirs.push(entry);
            }
            Ok(mut entry) => {
                // Show file operands as given, like ls (elx src/main.rs prints src/main.rs).
                entry.name = path.to_string_lossy().into_owned();
                entry.raw_name = path.clone().into_os_string();
                files.push(entry);
            }
            Err(err) => {
                eprintln!(
                    "elx: cannot access '{}': {}",
                    display::formatter::escape_terminal_os(path.as_os_str()),
                    fs::walker::io_message(&err)
                );
                errors += 1;
            }
        }
    }

    // One write per line through the default line-buffered stdout costs a syscall per entry.
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    // ls -R names every directory, the first one included.
    let with_headers = args.paths.len() > 1 || args.recursive;
    if !files.is_empty() {
        if options.git_status {
            add_file_statuses(&mut files);
        }
        if args.total_size {
            errors += fs::size::fill(&mut files);
        }
        sort_entries(&mut files, &sort_opts);
        render_entries(&mut out, files, &args, &formatter)?;
        if !dirs.is_empty() {
            writeln!(out)?;
        }
    }

    sort_entries(&mut dirs, &sort_opts);
    let mut hidden = HiddenCounts::default();
    for (i, dir) in dirs.iter().enumerate() {
        if with_headers {
            if i > 0 {
                writeln!(out)?;
            }
            writeln!(
                out,
                "{}:",
                display::formatter::escape_terminal_os(dir.path.as_os_str())
            )?;
        }
        // Walk errors go to stderr while the walk runs: show everything before them first.
        out.flush()?;
        let stats = list_directory(&mut out, &dir.path, &args, &formatter, &sort_opts)?;
        hidden.add(&stats.hidden);
        errors += stats.errors;
    }

    if options.hidden_summary
        && let Some(summary) = hidden_summary(&hidden)
    {
        if !std::io::IsTerminal::is_terminal(&std::io::stdout()) {
            out.flush()?;
            eprintln!("{summary}");
        } else if options.color {
            let summary = theme.colors.paint(theme::colors::Role::Summary, summary);
            writeln!(out, "{summary}")?;
        } else {
            writeln!(out, "{summary}")?;
        }
    }
    out.flush()?;

    if errors > 0 {
        // process::exit skips destructors, so flush buffered (piped) output first.
        let _ = std::io::Write::flush(&mut std::io::stdout());
        std::process::exit(1);
    }
    Ok(())
}

/// One git status run per repository, limited to the given files.
fn add_file_statuses(files: &mut [fs::entry::Entry]) {
    let mut by_repo: std::collections::HashMap<std::path::PathBuf, (gix::Repository, Vec<usize>)> =
        std::collections::HashMap::new();
    for (i, entry) in files.iter().enumerate() {
        let status_path = git::status_path(&entry.abs_path);
        if let Some(repo) = status_path.parent().and_then(git::find_repo) {
            by_repo
                .entry(repo.git_dir().to_path_buf())
                .or_insert_with(|| (repo, Vec::new()))
                .1
                .push(i);
        }
    }
    for (repo, indices) in by_repo.into_values() {
        let scope: Vec<_> = indices.iter().map(|&i| files[i].abs_path.clone()).collect();
        let statuses = git::get_statuses(&repo, true, &scope);
        for i in indices {
            files[i].git_status = git::status_for_path(&statuses, &files[i].abs_path);
        }
    }
}

fn list_directory(
    out: &mut dyn Write,
    path: &std::path::Path,
    args: &Cli,
    formatter: &display::ColumnFormatter,
    sort_opts: &SortOptions,
) -> Result<fs::walker::WalkStats> {
    let options = formatter.options;
    let max_depth = if args.tree {
        options.depth.unwrap_or(usize::MAX)
    } else if args.recursive {
        usize::MAX
    } else {
        1
    };

    let walker = Walker::new(
        path,
        WalkOptions {
            show_hidden: options.show_hidden,
            git_ignore: options.git_ignore,
            ignore_files: options.ignore_files,
            max_depth,
            ignore_globs: options.ignore_globs.clone(),
            cli_ignore_globs: args.ignore.clone(),
            collapse_globs: options.collapse_globs.clone(),
            count_hidden: options.hidden_summary,
            fs_order: sort_opts.by == config::SortKey::None,
            git_status: options.git_status,
        },
    );
    if args.changed && git::find_repo(path).is_none() {
        eprintln!(
            "elx: --changed: {} is not inside a git repository",
            display::formatter::escape_terminal_os(path.as_os_str())
        );
    }
    let filter = EntryFilter {
        changed: args.changed,
        only: if args.only.is_empty() {
            None
        } else {
            Some(fs::walker::build_matcher(path, &args.only)?)
        },
        dirs_only: args.dirs_only,
        files_only: args.files_only,
        larger: args.larger,
        smaller: args.smaller,
        newer: args.newer,
        older: args.older,
    };
    let (mut entries, mut stats) = walker.collect()?;
    // Before the filters: --larger/--smaller and -S use the totals.
    if args.total_size {
        stats.errors += fs::size::fill(&mut entries);
    }
    let mut entries = filter.apply(entries);
    sort_entries(&mut entries, sort_opts);
    if args.recursive {
        render_sections(out, entries, args, formatter)?;
    } else {
        render_entries(out, entries, args, formatter)?;
    }
    Ok(stats)
}

/// `-R`: this directory's entries, then each subdirectory as its own `path:` section.
fn render_sections(
    out: &mut dyn Write,
    mut entries: Vec<fs::entry::Entry>,
    args: &Cli,
    formatter: &display::ColumnFormatter,
) -> std::io::Result<()> {
    let subdirs: Vec<_> = entries
        .iter_mut()
        .filter_map(|e| e.children.take().map(|children| (e.path.clone(), children)))
        .collect();
    render_entries(out, entries, args, formatter)?;
    for (path, children) in subdirs {
        writeln!(out)?;
        writeln!(
            out,
            "{}:",
            display::formatter::escape_terminal_os(path.as_os_str())
        )?;
        render_sections(out, children, args, formatter)?;
    }
    Ok(())
}

fn value_name<T: clap::ValueEnum>(value: T) -> String {
    value
        .to_possible_value()
        .map(|v| format!("{:?}", v.get_name()))
        .unwrap_or_default()
}

fn effective_config(
    options: &DisplayOptions,
    sort: &SortOptions,
    args: &Cli,
    theme: &str,
) -> String {
    let path = match Config::get_config_path() {
        Some(path) if path.exists() => display::formatter::escape_terminal_os(path.as_os_str()),
        Some(path) => format!(
            "{} (not found)",
            display::formatter::escape_terminal_os(path.as_os_str())
        ),
        None => "none (neither XDG_CONFIG_HOME nor HOME is set)".to_string(),
    };
    let sections: Vec<&str> = [
        (args.long, "[long]"),
        (args.show_hidden(), "[all]"),
        (args.tree, "[tree]"),
        (
            !std::io::IsTerminal::is_terminal(&std::io::stdout()),
            "[when_not_tty]",
        ),
    ]
    .into_iter()
    .filter_map(|(on, name)| on.then_some(name))
    .collect();
    let active = if sections.is_empty() {
        "none".to_string()
    } else {
        sections.join(", ")
    };
    let depth = options.depth.map_or_else(
        || "# depth = unlimited".to_string(),
        |d| format!("depth = {d}"),
    );
    let secondary = sort.secondary_by.map_or_else(
        || "# secondary_by = (none)".to_string(),
        |k| format!("secondary_by = {}", value_name(k)),
    );
    format!(
        "# Effective settings for this invocation, not a config file.
# config: {path}
# active sections: {active}
# theme: {theme}
icons = {icons}
color = {color}
classify = {classify}
one_per_line = {one_per_line}
git_ignore = {git_ignore}
git_status = {git_status}  # computed only when something shows it; off with --no-git
show_hidden = {show_hidden}
ignore_files = {ignore_files}
ignore = {ignore:?}
collapse = {collapse:?}
show_hidden_summary = {summary}
{depth}

[long]
columns = {columns:?}
headers = {headers}
autohide_columns = {autohide}
permissions_format = {permissions}

[hyperlinks]
enabled = {hyperlinks}
files = {link_files}
dirs = {link_dirs}
symlinks = {link_symlinks}
executables = {link_executables}

[sort]
by = {by}{descending}
{secondary}
ignore_case = {ignore_case}
reverse = {reverse}
group_dirs = {group_dirs}
dotfiles_first = {dotfiles_first}
",
        icons = options.icons,
        color = options.color,
        hyperlinks = options.hyperlinks.enabled,
        link_files = options.hyperlinks.files,
        link_dirs = options.hyperlinks.dirs,
        link_symlinks = options.hyperlinks.symlinks,
        link_executables = options.hyperlinks.executables,
        columns = options
            .columns
            .iter()
            .map(|c| format!("{c:?}").to_lowercase())
            .collect::<Vec<_>>(),
        headers = options.headers,
        autohide = options.autohide_columns,
        classify = options.classify,
        one_per_line = options.one_per_line,
        git_ignore = value_name(options.git_ignore),
        git_status = options.git_status,
        show_hidden = options.show_hidden,
        ignore_files = options.ignore_files,
        ignore = options.ignore_globs,
        collapse = options.collapse_globs,
        summary = options.hidden_summary,
        permissions = value_name(options.permissions_format),
        by = value_name(sort.by),
        descending = if sort.by_descending {
            "  # descending (-t, -S)"
        } else {
            ""
        },
        ignore_case = sort.ignore_case,
        reverse = sort.reverse,
        group_dirs = value_name(sort.group_dirs),
        dotfiles_first = sort.dotfiles_first,
    )
}

fn hidden_summary(hidden: &HiddenCounts) -> Option<String> {
    let parts: Vec<String> = [
        (hidden.dotfiles, "dotfiles", " (-a)"),
        (hidden.gitignored, "gitignored", " (-G)"),
        (hidden.cli_pattern, "by --ignore", ""),
        (hidden.pattern, "by config pattern", " (--no-config-ignore)"),
        (hidden.ignore_files, "by ignore files", " (-u)"),
    ]
    .into_iter()
    .filter(|(count, _, _)| *count > 0)
    .map(|(count, what, hint)| format!("{count} {what}{hint}"))
    .collect();
    (!parts.is_empty()).then(|| format!("{} hidden: {}", hidden.total(), parts.join(", ")))
}

/// `--filter`: profile patterns become `--only` and `--ignore` patterns. Profile ignores go
/// before the command-line ones, so `--ignore '!x'` can still re-include.
fn apply_filter_profiles(args: &mut Cli, config: &Config) -> Result<(), String> {
    let mut ignore = Vec::new();
    for name in &args.filter {
        let Some(profile) = config.filter.get(name) else {
            let known: Vec<&str> = config.filter.keys().map(String::as_str).collect();
            return Err(if known.is_empty() {
                format!("unknown filter profile '{name}': the config defines none ([filter.NAME])")
            } else {
                format!(
                    "unknown filter profile '{name}' (defined: {})",
                    known.join(", ")
                )
            });
        };
        ignore.extend(profile.ignore.iter().cloned());
        args.only.extend(profile.only.iter().cloned());
    }
    ignore.append(&mut args.ignore);
    args.ignore = ignore;
    Ok(())
}

fn build_sort_options(cli: &Cli, options: &DisplayOptions) -> SortOptions {
    let mut opts = SortOptions::from(&options.sort);

    let (cli_key, shorthand_forces_reverse) = cli.resolve_sort_key();
    if let Some(key) = cli_key {
        opts.by = key;
    }
    if shorthand_forces_reverse {
        opts.by_descending = true;
    }
    // Like ls: -r flips whatever order is in effect, so -tr lists oldest first.
    if cli.reverse {
        opts.reverse = !opts.reverse;
    }

    if cli.dotfiles_first {
        opts.dotfiles_first = true;
    }
    if cli.case_sensitive {
        opts.ignore_case = false;
    }

    opts
}

fn render_entries(
    out: &mut dyn Write,
    entries: Vec<fs::entry::Entry>,
    args: &Cli,
    formatter: &display::ColumnFormatter,
) -> std::io::Result<()> {
    let (theme, options) = (formatter.theme, formatter.options);
    if args.tree {
        display::tree::TreeView::new(&entries, formatter).render(out)
    } else if args.long {
        LongView::new(&entries, formatter).render(out)
    } else {
        let terminal_width = get_terminal_width();
        let grid_entries: Vec<GridEntry> = entries
            .iter()
            .map(|entry| {
                let cell = display::formatter::name_cell(theme, options, entry, false);
                GridEntry {
                    display_name: cell.content,
                    display_width: cell.width,
                }
            })
            .collect();

        let output = render(GridOptions {
            terminal_width,
            entries: grid_entries,
            one_per_line: options.one_per_line,
        });
        out.write_all(output.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::build_sort_options;
    use crate::cli::Cli;
    use crate::config::Config;
    use clap::Parser;

    /// (`by_descending`, `reverse`)
    fn order(args: &[&str], config_reverse: bool) -> (bool, bool) {
        let cli = Cli::try_parse_from(std::iter::once("elx").chain(args.iter().copied())).unwrap();
        let mut config = Config::default();
        config.sort.reverse = config_reverse;
        let options = crate::display::DisplayOptions::new(&config, &cli);
        let opts = build_sort_options(&cli, &options);
        (opts.by_descending, opts.reverse)
    }

    #[test]
    fn hidden_summary_lists_only_nonzero_reasons() {
        use super::{HiddenCounts, hidden_summary};
        assert_eq!(hidden_summary(&HiddenCounts::default()), None);
        let counts = HiddenCounts {
            dotfiles: 3,
            pattern: 2,
            cli_pattern: 1,
            ..Default::default()
        };
        assert_eq!(
            hidden_summary(&counts).as_deref(),
            Some(
                "6 hidden: 3 dotfiles (-a), 1 by --ignore, 2 by config pattern (--no-config-ignore)"
            )
        );
    }

    #[test]
    fn reverse_flag_flips_the_effective_order() {
        assert_eq!(order(&[], false), (false, false));
        assert_eq!(order(&["-r"], false), (false, true));
        assert_eq!(order(&["-t"], false), (true, false));
        assert_eq!(order(&["-tr"], false), (true, true));
        assert_eq!(order(&["-Sr"], false), (true, true));
        assert_eq!(order(&["-r"], true), (false, false));
    }
}
