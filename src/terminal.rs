use std::{
    path::Path,
    process::{Command, Stdio},
    thread,
};

fn valid_job_id(job_id: &str) -> bool {
    job_id.len() == 36
        && job_id.starts_with("job_")
        && job_id[4..]
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn terminal_invocation(terminal: &str, cli: &str, job_id: &str) -> (String, Vec<String>) {
    let name = Path::new(terminal)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(terminal);
    let separator = match name {
        "gnome-terminal" | "kgx" | "ptyxis" | "kitty" => "--",
        _ => "-e",
    };
    (
        terminal.to_string(),
        vec![separator.into(), cli.into(), "dev-shell".into(), job_id.into()],
    )
}

/// Launch the core CLI in a real local terminal. Key generation, grant lifecycle,
/// host-key pinning and the interactive SSH process stay in the reviewed core CLI.
pub fn open_dev_shell(job_id: &str) -> Result<String, String> {
    if !valid_job_id(job_id) {
        return Err("The selected job has an invalid identifier".into());
    }
    let cli = std::env::var("BGFM_CLI").unwrap_or_else(|_| "bgfm".into());
    if cli.is_empty() {
        return Err("BGFM_CLI must name the core CLI executable".into());
    }
    let mut candidates = Vec::new();
    if let Ok(configured) = std::env::var("BGFM_TERMINAL")
        && !configured.is_empty()
    {
        candidates.push(configured);
    }
    for candidate in [
        "x-terminal-emulator",
        "kgx",
        "gnome-terminal",
        "konsole",
        "xfce4-terminal",
        "alacritty",
        "xterm",
    ] {
        candidates.push(candidate.into());
    }
    let mut failures = Vec::new();
    for terminal in candidates {
        let (program, arguments) = terminal_invocation(&terminal, &cli, job_id);
        match Command::new(&program)
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(mut child) => {
                thread::spawn(move || {
                    let _ = child.wait();
                });
                return Ok(format!("Opened a local terminal for {job_id}"));
            }
            Err(error) => failures.push(format!("{terminal}: {error}")),
        }
    }
    Err(format!(
        "No supported local terminal could launch the BGFM CLI. Install bgfm and a terminal, or set BGFM_TERMINAL. {}",
        failures.join("; ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launcher_uses_direct_arguments_and_validates_job_id() {
        let id = "job_0123456789abcdef0123456789abcdef";
        let (_, arguments) = terminal_invocation("x-terminal-emulator", "/usr/bin/bgfm", id);
        assert_eq!(arguments, ["-e", "/usr/bin/bgfm", "dev-shell", id]);
        assert!(!valid_job_id("job_short"));
        assert!(!valid_job_id("job_0123456789ABCDEF0123456789abcdef"));
        assert!(valid_job_id(id));
    }
}
