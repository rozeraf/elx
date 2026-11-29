use super::style::parse_style;
use crossterm::style::{ContentStyle, StyledContent};
use std::fs::Metadata;

/// What a piece of output is; each role has its own style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    File,
    Dir,
    Symlink,
    Executable,
    SymlinkTarget,
    NameIgnored,
    Size,
    Date,
    Owner,
    Group,
    Header,
    PermTypeDir,
    PermTypeFile,
    PermTypeOther,
    PermRead,
    PermWrite,
    PermExec,
    PermSetuid,
    PermSetuidNoexec,
    PermSticky,
    PermStickyNoexec,
    PermNone,
    PermOctal,
    GitConflict,
    GitModified,
    GitAdded,
    GitDeleted,
    GitUntracked,
    GitIgnored,
    Collapsed,
    Summary,
}

/// Every role with its config key and built-in style, in `Role` order. The single source for
/// the built-in palette, config keys and the template.
pub const ROLES: &[(Role, &str, &str)] = &[
    (Role::File, "file", "normal"),
    (Role::Dir, "dir", "bold brightblue"),
    (Role::Symlink, "symlink", "brightcyan"),
    (Role::Executable, "executable", "bold brightgreen"),
    (Role::SymlinkTarget, "symlink_target", "brightcyan"),
    (Role::NameIgnored, "name_ignored", "brightblack"),
    (Role::Size, "size", "brightgreen"),
    (Role::Date, "date", "brightcyan"),
    (Role::Owner, "owner", "brightyellow"),
    (Role::Group, "group", "brightyellow"),
    (Role::Header, "header", "ul"),
    (Role::PermTypeDir, "perm_type_dir", "brightblue"),
    (Role::PermTypeFile, "perm_type_file", "white"),
    (Role::PermTypeOther, "perm_type_other", "brightcyan"),
    (Role::PermRead, "perm_read", "brightyellow"),
    (Role::PermWrite, "perm_write", "brightred"),
    (Role::PermExec, "perm_exec", "brightgreen"),
    (Role::PermSetuid, "perm_setuid", "brightmagenta"),
    (Role::PermSetuidNoexec, "perm_setuid_noexec", "magenta"),
    (Role::PermSticky, "perm_sticky", "brightcyan"),
    (Role::PermStickyNoexec, "perm_sticky_noexec", "cyan"),
    (Role::PermNone, "perm_none", "white"),
    (Role::PermOctal, "perm_octal", "brightyellow"),
    (Role::GitConflict, "git_conflict", "brightred"),
    (Role::GitModified, "git_modified", "brightyellow"),
    (Role::GitAdded, "git_added", "brightgreen"),
    (Role::GitDeleted, "git_deleted", "brightred"),
    (Role::GitUntracked, "git_untracked", "brightblue"),
    (Role::GitIgnored, "git_ignored", "white"),
    (Role::Collapsed, "collapsed", "brightblack"),
    (Role::Summary, "summary", "brightblack"),
];

pub struct Palette(Vec<ContentStyle>);

impl Palette {
    pub fn builtin() -> Self {
        Self(
            ROLES
                .iter()
                // Built-in styles are tested to parse; a failure here is a bug in ROLES.
                .map(|(_, _, style)| parse_style(style).unwrap_or_default())
                .collect(),
        )
    }

    pub fn style(&self, role: Role) -> ContentStyle {
        self.0[role as usize]
    }

    pub fn paint<D: std::fmt::Display>(&self, role: Role, content: D) -> StyledContent<D> {
        StyledContent::new(self.style(role), content)
    }

    pub fn name_role(metadata: &Metadata) -> Role {
        use std::os::unix::fs::MetadataExt;
        let file_type = metadata.file_type();
        if file_type.is_dir() {
            Role::Dir
        } else if file_type.is_symlink() {
            Role::Symlink
        } else if metadata.mode() & 0o111 != 0 {
            Role::Executable
        } else {
            Role::File
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Palette, ROLES};
    use crate::theme::style::parse_style;

    #[test]
    fn roles_are_in_enum_order_with_unique_keys_and_valid_styles() {
        for (i, (role, key, style)) in ROLES.iter().enumerate() {
            assert_eq!(*role as usize, i, "{key}");
            assert!(parse_style(style).is_ok(), "{key}: {style}");
            assert_eq!(
                ROLES.iter().filter(|(_, k, _)| k == key).count(),
                1,
                "{key}"
            );
        }
        assert_eq!(Palette::builtin().0.len(), ROLES.len());
    }
}
