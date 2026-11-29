use super::Kind;
use crate::fs::entry::Entry;

/// Icons by entry type, in `Kind` order: links and special files always get theirs; directories
/// and files fall back to them when no name or extension matched.
pub const TYPES: &[(Kind, &str, &str)] = &[
    (Kind::Dir, "dir", "\u{f115}"),
    (Kind::File, "file", "\u{f016}"),
    (Kind::Executable, "executable", "\u{f471}"),
    (Kind::Symlink, "symlink", "\u{f481}"),
    (Kind::SymlinkDir, "symlink_dir", "\u{f482}"),
    (Kind::BrokenSymlink, "broken_symlink", "\u{f0338}"),
    (Kind::Pipe, "pipe", "\u{f07e5}"),
    (Kind::Socket, "socket", "\u{f1e6}"),
    (Kind::Device, "device", "\u{f02ca}"),
];

// Nerd Fonts v3 codepoints. Keys are lowercase and sorted for `binary_search` (checked by a test).
const DIRS: &[(&str, &str)] = &[
    (".cache", "\u{f107f}"),
    (".cargo", "\u{e7a8}"),
    (".config", "\u{e5fc}"),
    (".git", "\u{e5fb}"),
    (".github", "\u{e5fd}"),
    (".gnupg", "\u{f08ac}"),
    (".idea", "\u{e7b5}"),
    (".local", "\u{f10b5}"),
    (".ssh", "\u{f08ac}"),
    (".venv", "\u{e606}"),
    (".vscode", "\u{e70c}"),
    ("__pycache__", "\u{e606}"),
    ("assets", "\u{f024f}"),
    ("bin", "\u{f107f}"),
    ("build", "\u{f107f}"),
    ("config", "\u{e5fc}"),
    ("desktop", "\u{f07c0}"),
    ("dist", "\u{f107f}"),
    ("doc", "\u{f0c82}"),
    ("docs", "\u{f0c82}"),
    ("documents", "\u{f19f6}"),
    ("downloads", "\u{f024d}"),
    ("fonts", "\u{f031}"),
    ("home", "\u{f10b5}"),
    ("images", "\u{f024f}"),
    ("lib", "\u{f0c82}"),
    ("migrations", "\u{f01bc}"),
    ("music", "\u{f1359}"),
    ("node_modules", "\u{e5fa}"),
    ("pictures", "\u{f024f}"),
    ("projects", "\u{f069d}"),
    ("public", "\u{f024c}"),
    ("scripts", "\u{f107f}"),
    ("src", "\u{f0c82}"),
    ("target", "\u{f107f}"),
    ("templates", "\u{f19f6}"),
    ("test", "\u{f069d}"),
    ("tests", "\u{f069d}"),
    ("vendor", "\u{f06eb}"),
    ("venv", "\u{e606}"),
    ("videos", "\u{f19fa}"),
];

const NAMES: &[(&str, &str)] = &[
    (".bash_profile", "\u{e691}"),
    (".bashrc", "\u{e691}"),
    (".clang-format", "\u{e615}"),
    (".dockerignore", "\u{e650}"),
    (".editorconfig", "\u{e652}"),
    (".env", "\u{f084}"),
    (".eslintrc", "\u{e655}"),
    (".gitattributes", "\u{e702}"),
    (".gitconfig", "\u{e702}"),
    (".gitignore", "\u{e65d}"),
    (".gitmodules", "\u{e702}"),
    (".htaccess", "\u{e615}"),
    (".npmrc", "\u{e71e}"),
    (".prettierrc", "\u{e6b4}"),
    (".profile", "\u{e691}"),
    (".srcinfo", "\u{f303}"),
    (".vimrc", "\u{e62b}"),
    (".zprofile", "\u{e691}"),
    (".zshenv", "\u{e691}"),
    (".zshrc", "\u{e691}"),
    ("authorized_keys", "\u{f0306}"),
    ("authors", "\u{f0849}"),
    ("build.gradle", "\u{e660}"),
    ("cargo.lock", "\u{e68b}"),
    ("cargo.toml", "\u{e68b}"),
    ("changelog", "\u{f02da}"),
    ("changelog.md", "\u{f02da}"),
    ("cmakelists.txt", "\u{e673}"),
    ("compose.yaml", "\u{e650}"),
    ("compose.yml", "\u{e650}"),
    ("containerfile", "\u{e650}"),
    ("copying", "\u{e60a}"),
    ("docker-compose.yaml", "\u{e650}"),
    ("docker-compose.yml", "\u{e650}"),
    ("dockerfile", "\u{e650}"),
    ("favicon.ico", "\u{e623}"),
    ("flake.lock", "\u{f313}"),
    ("flake.nix", "\u{f313}"),
    ("gemfile", "\u{e605}"),
    ("gemfile.lock", "\u{e605}"),
    ("gnumakefile", "\u{e673}"),
    ("go.mod", "\u{e627}"),
    ("go.sum", "\u{e627}"),
    ("gradlew", "\u{e660}"),
    ("id_ed25519", "\u{f0306}"),
    ("id_rsa", "\u{f0306}"),
    ("init.lua", "\u{e6ae}"),
    ("jenkinsfile", "\u{e66e}"),
    ("justfile", "\u{e673}"),
    ("known_hosts", "\u{f0306}"),
    ("license", "\u{e60a}"),
    ("license.md", "\u{e60a}"),
    ("license.txt", "\u{e60a}"),
    ("makefile", "\u{e673}"),
    ("package-lock.json", "\u{e71e}"),
    ("package.json", "\u{e71e}"),
    ("pkgbuild", "\u{f303}"),
    ("pom.xml", "\u{e674}"),
    ("pyproject.toml", "\u{e606}"),
    ("rakefile", "\u{e605}"),
    ("readme", "\u{e66a}"),
    ("readme.md", "\u{e66a}"),
    ("requirements.txt", "\u{e606}"),
    ("rust-toolchain.toml", "\u{e68b}"),
    ("security.md", "\u{f099d}"),
    ("setup.py", "\u{e606}"),
    ("todo.md", "\u{e69c}"),
    ("tsconfig.json", "\u{e69d}"),
    ("vagrantfile", "\u{e8d0}"),
    ("yarn.lock", "\u{e6a7}"),
];

/// Last extension, or the last two segments (`tar.gz`).
const EXTENSIONS: &[(&str, &str)] = &[
    ("7z", "\u{e6aa}"),
    ("a", "\u{f471}"),
    ("adoc", "\u{e64e}"),
    ("ai", "\u{e669}"),
    ("asc", "\u{f033e}"),
    ("asm", "\u{e637}"),
    ("avi", "\u{e69f}"),
    ("bak", "\u{f006f}"),
    ("bash", "\u{e691}"),
    ("bat", "\u{e629}"),
    ("bib", "\u{e69b}"),
    ("bmp", "\u{e60d}"),
    ("bz2", "\u{e6aa}"),
    ("c", "\u{e61e}"),
    ("cc", "\u{e61d}"),
    ("cer", "\u{f0124}"),
    ("cfg", "\u{e615}"),
    ("cjs", "\u{e60c}"),
    ("clj", "\u{e642}"),
    ("cmake", "\u{e673}"),
    ("cmd", "\u{e629}"),
    ("coffee", "\u{e61b}"),
    ("conf", "\u{e615}"),
    ("cpp", "\u{e61d}"),
    ("cr", "\u{e62f}"),
    ("crt", "\u{f0124}"),
    ("cs", "\u{e648}"),
    ("css", "\u{e614}"),
    ("csv", "\u{e64a}"),
    ("cxx", "\u{e61d}"),
    ("d", "\u{e651}"),
    ("dart", "\u{e64c}"),
    ("db", "\u{e64d}"),
    ("deb", "\u{f306}"),
    ("desktop", "\u{f08c6}"),
    ("diff", "\u{f440}"),
    ("dll", "\u{e62a}"),
    ("doc", "\u{e6a5}"),
    ("dockerfile", "\u{e650}"),
    ("docx", "\u{e6a5}"),
    ("el", "\u{e632}"),
    ("elm", "\u{e62c}"),
    ("env", "\u{f084}"),
    ("epub", "\u{f05da}"),
    ("erb", "\u{e605}"),
    ("erl", "\u{e7b1}"),
    ("ex", "\u{e62d}"),
    ("exe", "\u{e62a}"),
    ("exs", "\u{e653}"),
    ("fish", "\u{e691}"),
    ("flac", "\u{e638}"),
    ("fs", "\u{e65a}"),
    ("gd", "\u{e65f}"),
    ("gif", "\u{e60d}"),
    ("go", "\u{e627}"),
    ("gpg", "\u{f033e}"),
    ("gql", "\u{e662}"),
    ("gradle", "\u{e660}"),
    ("graphql", "\u{e662}"),
    ("gz", "\u{e6aa}"),
    ("h", "\u{e61e}"),
    ("hbs", "\u{e60f}"),
    ("hh", "\u{e61d}"),
    ("hpp", "\u{e61d}"),
    ("hs", "\u{e61f}"),
    ("htm", "\u{e60e}"),
    ("html", "\u{e60e}"),
    ("http", "\u{f059f}"),
    ("ico", "\u{e623}"),
    ("img", "\u{f05ee}"),
    ("ini", "\u{e615}"),
    ("ipynb", "\u{e678}"),
    ("iso", "\u{f05ee}"),
    ("jar", "\u{e66d}"),
    ("java", "\u{e66d}"),
    ("jl", "\u{e624}"),
    ("jpeg", "\u{e60d}"),
    ("jpg", "\u{e60d}"),
    ("js", "\u{e60c}"),
    ("json", "\u{f0626}"),
    ("jsonc", "\u{f0626}"),
    ("jsx", "\u{e625}"),
    ("key", "\u{f084}"),
    ("kt", "\u{e634}"),
    ("kts", "\u{e634}"),
    ("less", "\u{e60b}"),
    ("lock", "\u{e672}"),
    ("log", "\u{f0bc2}"),
    ("lua", "\u{e620}"),
    ("m4a", "\u{e638}"),
    ("markdown", "\u{e609}"),
    ("md", "\u{e609}"),
    ("mjs", "\u{e60c}"),
    ("mk", "\u{e673}"),
    ("mkv", "\u{e69f}"),
    ("ml", "\u{e67a}"),
    ("mov", "\u{e69f}"),
    ("mp3", "\u{e638}"),
    ("mp4", "\u{e69f}"),
    ("msi", "\u{e62a}"),
    ("mts", "\u{e628}"),
    ("nim", "\u{e677}"),
    ("nix", "\u{f313}"),
    ("o", "\u{f471}"),
    ("odp", "\u{f0227}"),
    ("ods", "\u{e6a6}"),
    ("odt", "\u{e6a5}"),
    ("ogg", "\u{e638}"),
    ("opus", "\u{e638}"),
    ("org", "\u{e633}"),
    ("otf", "\u{e659}"),
    ("patch", "\u{f440}"),
    ("pdf", "\u{e67d}"),
    ("pem", "\u{f084}"),
    ("php", "\u{e608}"),
    ("pl", "\u{e67e}"),
    ("pm", "\u{e67e}"),
    ("png", "\u{e60d}"),
    ("ppt", "\u{f0227}"),
    ("pptx", "\u{f0227}"),
    ("prisma", "\u{e684}"),
    ("proto", "\u{f0169}"),
    ("ps", "\u{e67d}"),
    ("ps1", "\u{e683}"),
    ("psd", "\u{e67f}"),
    ("pug", "\u{e686}"),
    ("purs", "\u{e630}"),
    ("py", "\u{e606}"),
    ("pyi", "\u{e606}"),
    ("r", "\u{e68a}"),
    ("rar", "\u{e6aa}"),
    ("rb", "\u{e605}"),
    ("rpm", "\u{f316}"),
    ("rs", "\u{e7a8}"),
    ("rst", "\u{e64e}"),
    ("rtf", "\u{e6a5}"),
    ("s", "\u{e637}"),
    ("sass", "\u{e603}"),
    ("scala", "\u{e68e}"),
    ("scss", "\u{e603}"),
    ("service", "\u{f0493}"),
    ("sh", "\u{e691}"),
    ("sig", "\u{f033e}"),
    ("so", "\u{f471}"),
    ("sol", "\u{e656}"),
    ("sql", "\u{e64d}"),
    ("sqlite", "\u{e64d}"),
    ("sqlite3", "\u{e64d}"),
    ("svelte", "\u{e697}"),
    ("svg", "\u{e698}"),
    ("swift", "\u{e699}"),
    ("swp", "\u{e62b}"),
    ("tar", "\u{e6aa}"),
    ("tar.bz2", "\u{e6aa}"),
    ("tar.gz", "\u{e6aa}"),
    ("tar.xz", "\u{e6aa}"),
    ("tar.zst", "\u{e6aa}"),
    ("tex", "\u{e69b}"),
    ("tf", "\u{e69a}"),
    ("tgz", "\u{e6aa}"),
    ("tif", "\u{e60d}"),
    ("tiff", "\u{e60d}"),
    ("timer", "\u{f0493}"),
    ("tmp", "\u{f0150}"),
    ("toml", "\u{e6b2}"),
    ("torrent", "\u{f0347}"),
    ("ts", "\u{e628}"),
    ("tsv", "\u{e64a}"),
    ("tsx", "\u{e625}"),
    ("ttf", "\u{e659}"),
    ("twig", "\u{e61c}"),
    ("txt", "\u{e64e}"),
    ("url", "\u{f059f}"),
    ("v", "\u{e6ac}"),
    ("vala", "\u{e69e}"),
    ("vim", "\u{e62b}"),
    ("vue", "\u{e6a0}"),
    ("wasm", "\u{e6a1}"),
    ("wav", "\u{e638}"),
    ("webm", "\u{e69f}"),
    ("webp", "\u{e60d}"),
    ("woff", "\u{e659}"),
    ("woff2", "\u{e659}"),
    ("xcf", "\u{f338}"),
    ("xls", "\u{e6a6}"),
    ("xlsx", "\u{e6a6}"),
    ("xml", "\u{e619}"),
    ("xz", "\u{e6aa}"),
    ("yaml", "\u{e6a8}"),
    ("yml", "\u{e6a8}"),
    ("zig", "\u{e6a9}"),
    ("zip", "\u{e6aa}"),
    ("zsh", "\u{e6b9}"),
    ("zst", "\u{e6aa}"),
];

fn find(table: &'static [(&str, &str)], key: &str) -> Option<&'static str> {
    table
        .binary_search_by(|(k, _)| (*k).cmp(key))
        .ok()
        .map(|i| table[i].1)
}

pub struct IconManager;

impl IconManager {
    pub fn new() -> Self {
        Self
    }

    /// Links and special files by type; then a directory by name; a file by exact name, compound
    /// extension, last extension; then the type icon.
    pub fn get_icon(&self, entry: &Entry) -> &str {
        let kind = super::kind(entry);
        if !matches!(kind, Kind::Dir | Kind::File | Kind::Executable) {
            return TYPES[kind as usize].2;
        }
        let name = entry.name.to_lowercase();
        let found = if kind == Kind::Dir {
            find(DIRS, &name)
        } else {
            let (compound, last) = super::extensions(&name);
            find(NAMES, &name).or_else(|| {
                [compound, last]
                    .into_iter()
                    .flatten()
                    .find_map(|e| find(EXTENSIONS, e))
            })
        };
        found.unwrap_or(TYPES[kind as usize].2)
    }
}

/// Whether a Nerd Font is installed: the terminal's font cannot be queried, so this is the best
/// guess. Nerd Fonts files are named `*NerdFont*` (e.g. `JetBrainsMonoNerdFont-Regular.ttf`).
pub fn nerd_font_installed() -> bool {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| home.as_ref().map(|h| h.join(".local/share")));
    let mut dirs = vec![
        std::path::PathBuf::from("/usr/share/fonts"),
        std::path::PathBuf::from("/usr/local/share/fonts"),
    ];
    dirs.extend(data_home.map(|d| d.join("fonts")));
    dirs.extend(home.map(|h| h.join(".fonts")));
    dirs.iter().any(|dir| contains_nerd_font(dir, 4))
}

fn contains_nerd_font(dir: &std::path::Path, depth: usize) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.contains("NerdFont") || name.contains("Nerd Font") {
            return true;
        }
        if depth > 0
            // Font directories are often symlinks; the depth limit stops symlink loops.
            && entry.path().is_dir()
            && contains_nerd_font(&entry.path(), depth - 1)
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{DIRS, EXTENSIONS, NAMES, TYPES};

    #[test]
    fn tables_are_sorted_unique_lowercase_private_use_glyphs() {
        for table in [DIRS, NAMES, EXTENSIONS] {
            for pair in table.windows(2) {
                assert!(pair[0].0 < pair[1].0, "{} before {}", pair[0].0, pair[1].0);
            }
            for (key, glyph) in table {
                assert_eq!(*key, key.to_lowercase());
                assert!(is_private_use(glyph), "{key}");
            }
        }
        for (i, (kind, key, glyph)) in TYPES.iter().enumerate() {
            assert_eq!(*kind as usize, i, "{key}");
            assert!(is_private_use(glyph), "{key}");
        }
    }

    /// Nerd Fonts glyphs live in the private use areas; anything else is a typo.
    fn is_private_use(glyph: &str) -> bool {
        let mut chars = glyph.chars();
        let c = chars.next().map_or(0, u32::from);
        chars.next().is_none()
            && ((0xe000..=0xf8ff).contains(&c) || (0xf0000..=0xffffd).contains(&c))
    }
}
