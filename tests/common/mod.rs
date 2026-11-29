use std::process::Command;

/// elx with nothing from the host environment: no `ELX_*`, `LS_COLORS`, `NO_COLOR`, `TERM` or
/// `GIT_*`, and no config file unless the test sets `XDG_CONFIG_HOME` (`HOME` is gone too, and the
/// passwd home would otherwise bring in the developer's own config). `PATH` stays: gix may run git.
pub fn elx() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_elx"));
    command
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("XDG_CONFIG_HOME", "/nonexistent/elx-test-config");
    command
}
