use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CmdResult {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

pub fn run(cmd: &str, args: &[&str]) -> CmdResult {
    match Command::new(cmd).args(args).output() {
        Ok(o) => CmdResult {
            ok: o.status.success(),
            stdout: String::from_utf8_lossy(&o.stdout).to_string(),
            stderr: String::from_utf8_lossy(&o.stderr).to_string(),
        },
        Err(e) => CmdResult {
            ok: false,
            stdout: String::new(),
            stderr: e.to_string(),
        },
    }
}

pub fn run_shell(script: &str) -> CmdResult {
    run("sh", &["-c", script])
}
