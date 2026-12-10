//! The shell of the user and the programs it would find, and the only module
//! that knows how each system has them.

use std::path::Path;

/// What goes before a command line for the shell.
pub const LINE_ARGUMENT: &str = if cfg!(windows) { "-Command" } else { "-c" };

/// The shell of the user: `$SHELL`, or PowerShell on Windows.
pub fn program() -> String {
    match cfg!(windows) {
        true => "powershell.exe".into(),
        false => std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into()),
    }
}

/// Whether `program` can be run: a path to a file, or a name found in
/// `path`. On Windows, also without its extension.
pub fn is_findable(program: &str, path: &str) -> bool {
    let extensions = match cfg!(windows) {
        true => std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into()),
        false => String::new(),
    };
    let names: Vec<String> = names(program, &extensions).collect();
    if program.contains(std::path::is_separator) {
        return names.iter().any(|name| Path::new(name).is_file());
    }
    std::env::split_paths(path).any(|folder| names.iter().any(|name| folder.join(name).is_file()))
}

/// `program` as it is, and with each of the `extensions`.
fn names<'a>(program: &'a str, extensions: &'a str) -> impl Iterator<Item = String> + 'a {
    let extensions = extensions.split(';').filter(|extension| !extension.is_empty());
    std::iter::once("").chain(extensions).map(move |extension| format!("{program}{extension}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_also_called_without_its_extension() {
        assert_eq!(names("git", ".COM;.EXE").collect::<Vec<_>>(), ["git", "git.COM", "git.EXE"]);
        assert_eq!(names("git", "").collect::<Vec<_>>(), ["git"]);
    }

    #[test]
    fn a_path_is_not_looked_for_in_the_others() {
        let this = std::env::current_exe().unwrap();
        assert!(is_findable(this.to_str().unwrap(), ""));
        assert!(!is_findable("no/such/program", ""));
        let folder = this.parent().unwrap().to_str().unwrap();
        assert!(is_findable(this.file_name().unwrap().to_str().unwrap(), folder));
    }
}
