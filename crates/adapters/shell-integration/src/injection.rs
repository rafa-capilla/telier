//! How each shell is made to read telier's scripts without touching the
//! user's files, the only module that knows the shells' variables: bash
//! reads `bash/rc.bash` instead of `~/.bashrc` (`--rcfile`; it reads the
//! user's itself), zsh finds `zsh/` in `ZDOTDIR` (the user's own, if any,
//! goes in `TELIER_ZDOTDIR`), and fish finds `fish/vendor_conf.d/` in
//! `XDG_DATA_DIRS` (the user's, in `TELIER_XDG_DATA_DIRS`). Each script puts
//! back what was changed for it.

use std::path::Path;

/// A shell telier has an integration for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bash,
    Zsh,
    Fish,
}

/// The shells, by the name of their program.
const KINDS: &[(&str, Kind)] = &[("bash", Kind::Bash), ("zsh", Kind::Zsh), ("fish", Kind::Fish)];

/// Where fish looks when `XDG_DATA_DIRS` is not set.
const DEFAULT_DATA_FOLDERS: &str = "/usr/local/share:/usr/share";

pub fn kind_of(program_name: &str) -> Option<Kind> {
    KINDS.iter().find(|(name, _)| *name == program_name).map(|(_, kind)| *kind)
}

/// The arguments and variables that start a shell of `kind` with the
/// scripts of `scripts`, given the variables it would have had (`lookup`).
pub fn start(
    kind: Kind,
    scripts: &Path,
    lookup: &dyn Fn(&str) -> Option<String>,
) -> (Vec<String>, Vec<(String, String)>) {
    let scripts_text = scripts.to_string_lossy();
    let variable = |name: &str, value: String| (name.to_string(), value);
    match kind {
        Kind::Bash => (vec!["--rcfile".into(), format!("{scripts_text}/bash/rc.bash")], vec![]),
        Kind::Zsh => {
            let mut variables = vec![variable("ZDOTDIR", format!("{scripts_text}/zsh"))];
            variables.extend(lookup("ZDOTDIR").map(|own| variable("TELIER_ZDOTDIR", own)));
            (vec![], variables)
        }
        Kind::Fish => {
            let own = lookup("XDG_DATA_DIRS").filter(|own| !own.is_empty());
            let searched = own.clone().unwrap_or_else(|| DEFAULT_DATA_FOLDERS.to_string());
            let mut variables = vec![variable("XDG_DATA_DIRS", format!("{scripts_text}:{searched}"))];
            variables.extend(own.map(|own| variable("TELIER_XDG_DATA_DIRS", own)));
            (vec![], variables)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn shells_are_known_by_their_program() {
        assert_eq!(kind_of("bash"), Some(Kind::Bash));
        assert_eq!(kind_of("fish"), Some(Kind::Fish));
        assert_eq!(kind_of("tcsh"), None);
    }

    #[test]
    fn bash_reads_the_script_instead_of_its_own_startup_file() {
        let (arguments, variables) = start(Kind::Bash, Path::new("/run/s"), &none);
        assert_eq!(arguments, ["--rcfile", "/run/s/bash/rc.bash"]);
        assert!(variables.is_empty());
    }

    #[test]
    fn zsh_keeps_the_users_folder_apart() {
        let pairs = |variables: Vec<(String, String)>| variables.into_iter().collect::<Vec<_>>();
        let (_, variables) = start(Kind::Zsh, Path::new("/run/s"), &none);
        assert_eq!(pairs(variables), [("ZDOTDIR".to_string(), "/run/s/zsh".to_string())]);
        let own = |name: &str| (name == "ZDOTDIR").then(|| "/home/u/.config/zsh".to_string());
        let (_, variables) = start(Kind::Zsh, Path::new("/run/s"), &own);
        assert_eq!(variables[1], ("TELIER_ZDOTDIR".to_string(), "/home/u/.config/zsh".to_string()));
    }

    #[test]
    fn fish_searches_the_scripts_first_and_then_what_it_would() {
        let (_, variables) = start(Kind::Fish, Path::new("/run/s"), &none);
        assert_eq!(variables, [("XDG_DATA_DIRS".to_string(), "/run/s:/usr/local/share:/usr/share".to_string())]);
        let own = |name: &str| (name == "XDG_DATA_DIRS").then(|| "/opt/share".to_string());
        let (_, variables) = start(Kind::Fish, Path::new("/run/s"), &own);
        assert_eq!(variables[0].1, "/run/s:/opt/share");
        assert_eq!(variables[1], ("TELIER_XDG_DATA_DIRS".to_string(), "/opt/share".to_string()));
    }
}
