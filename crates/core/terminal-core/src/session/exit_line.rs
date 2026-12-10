//! What the terminal does once its program has ended: a line over the
//! bottom where a command can be typed and run in the same pane (Enter), a
//! new shell started (Enter with nothing typed) or the pane closed (Escape).

/// How the program ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exit {
    /// What ran, as shown to the user: `shell` or the command.
    pub program: String,
    pub code: u32,
    /// The signal that ended it, by its description (`Killed`).
    pub signal: Option<String>,
    /// Why it could not start, if it did not.
    pub error: Option<String>,
}

impl Exit {
    pub fn describe(&self) -> String {
        match (&self.error, &self.signal) {
            (Some(error), _) => format!("cannot run {}: {error}", self.program),
            (None, Some(signal)) => format!("{} ended: {signal}", self.program),
            (None, None) => format!("{} exited (code {})", self.program, self.code),
        }
    }
}

/// When the program ends: close the pane, or ask with the exit line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnExit {
    Close,
    Ask,
}

impl OnExit {
    /// What follows this exit. A program that could not start always asks,
    /// so that the pane does not vanish without saying why; one that ended
    /// with other terminals beside it closes, as they are still there.
    pub fn after(self, exit: &Exit, alone: bool) -> OnExit {
        if exit.error.is_some() {
            OnExit::Ask
        } else if !alone {
            OnExit::Close
        } else {
            self
        }
    }
}

/// What the panel must do once the program has ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AfterExit {
    Close,
    NewShell,
    /// A command typed in the exit line, for the shell to run.
    Run(String),
}

/// What a key does in the exit line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExitKey {
    Close,
    Enter,
    Erase,
    Type(String),
}

pub struct ExitLine {
    pub exit: Exit,
    pub command: String,
}

impl ExitLine {
    pub fn new(exit: Exit) -> ExitLine {
        ExitLine { exit, command: String::new() }
    }

    /// Applies a key; what the panel must do, if the key decides it.
    pub fn key(&mut self, key: ExitKey) -> Option<AfterExit> {
        match key {
            ExitKey::Close => return Some(AfterExit::Close),
            ExitKey::Enter => {
                let command = self.command.trim();
                return Some(if command.is_empty() { AfterExit::NewShell } else { AfterExit::Run(command.into()) });
            }
            ExitKey::Erase => {
                self.command.pop();
            }
            ExitKey::Type(text) => self.command.push_str(&text),
        }
        None
    }

    /// Pasted text, on one line.
    pub fn paste(&mut self, text: &str) {
        self.command.extend(text.chars().map(|character| if character.is_control() { ' ' } else { character }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exit(error: Option<&str>) -> Exit {
        Exit { program: "htop".into(), code: 1, signal: None, error: error.map(str::to_string) }
    }

    #[test]
    fn enter_runs_what_is_typed_or_a_new_shell() {
        let mut line = ExitLine::new(exit(None));
        assert_eq!(line.key(ExitKey::Enter), Some(AfterExit::NewShell));
        for text in ["l", "s", "x"] {
            assert_eq!(line.key(ExitKey::Type(text.into())), None);
        }
        assert_eq!(line.key(ExitKey::Erase), None);
        line.paste(" -la\n");
        assert_eq!(line.key(ExitKey::Enter), Some(AfterExit::Run("ls -la".into())));
        assert_eq!(line.key(ExitKey::Close), Some(AfterExit::Close));
    }

    #[test]
    fn a_program_that_cannot_start_asks_instead_of_closing() {
        assert_eq!(OnExit::Close.after(&exit(None), true), OnExit::Close);
        assert_eq!(OnExit::Close.after(&exit(Some("not found")), true), OnExit::Ask);
        assert_eq!(OnExit::Ask.after(&exit(None), true), OnExit::Ask);
        assert_eq!(OnExit::Ask.after(&exit(None), false), OnExit::Close);
        assert_eq!(OnExit::Ask.after(&exit(Some("not found")), false), OnExit::Ask);
        assert_eq!(exit(Some("not found")).describe(), "cannot run htop: not found");
        assert_eq!(exit(None).describe(), "htop exited (code 1)");
        let killed = Exit { signal: Some("Killed".into()), ..exit(None) };
        assert_eq!(killed.describe(), "htop ended: Killed");
    }
}
