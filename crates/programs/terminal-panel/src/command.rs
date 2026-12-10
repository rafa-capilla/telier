//! What the terminal runs: the shell, a program given with `-e`, or a
//! command typed in the exit line; and what to do when the first one ends.

use terminal_core::session::OnExit;

/// What runs in the PTY.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Program {
    /// The user's: `$SHELL`, or PowerShell on Windows.
    Shell,
    /// A program and its arguments, as given after `-e`.
    Command(Vec<String>),
    /// A command line, for the shell.
    Line(String),
    /// A program and its arguments for the user's shell to run at its first
    /// prompt, as one of its jobs (see `shell-integration`); as
    /// [`Program::Command`] for a shell that telier has no integration for.
    InShell(Vec<String>),
}

impl Program {
    /// How the exit line names it.
    pub fn shown(&self) -> String {
        match self {
            Program::Shell => "shell".into(),
            Program::Command(words) | Program::InShell(words) => words.join(" "),
            Program::Line(line) => line.clone(),
        }
    }
}

/// The panel's arguments: `[--hold] [-e PROGRAM ARGS…]`. Without `-e`, the
/// shell, whose end always asks; with it, the program, whose end closes the
/// pane unless `--hold`.
pub fn parse(arguments: &[String]) -> Result<(Program, OnExit), String> {
    let mut hold = false;
    let mut remaining = arguments.iter();
    while let Some(argument) = remaining.next() {
        match argument.as_str() {
            "--hold" => hold = true,
            "-e" => {
                let words: Vec<String> = remaining.cloned().collect();
                if words.is_empty() {
                    return Err("-e needs a program".into());
                }
                return Ok((Program::Command(words), if hold { OnExit::Ask } else { OnExit::Close }));
            }
            other => return Err(format!("unknown argument {other}: the terminal takes [--hold] [-e PROGRAM ARGS…]")),
        }
    }
    Ok((Program::Shell, OnExit::Ask))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn the_shell_asks_and_a_program_closes_unless_held() {
        assert_eq!(parse(&[]), Ok((Program::Shell, OnExit::Ask)));
        assert_eq!(parse(&words("-e htop -d 5")), Ok((Program::Command(words("htop -d 5")), OnExit::Close)));
        assert_eq!(parse(&words("--hold -e ls --hold")), Ok((Program::Command(words("ls --hold")), OnExit::Ask)));
        assert!(parse(&words("-e")).is_err());
        assert!(parse(&words("htop")).is_err());
    }
}
