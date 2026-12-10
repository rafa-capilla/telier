//! Starting the user's shell with telier's integration: its startup files
//! run as always, on the terminal where the user sees them, and then, at
//! its first prompt, a program that telier asks for runs as a job of the
//! shell, so that it can be suspended and the shell is there when it ends.
//! Its words reach it each as one argument, in a file that the shell reads
//! once and removes, and are never parsed as shell code; the program is
//! the one found on the shell's `PATH`, never a function, an alias or a
//! builtin. Bash, zsh and fish; the scripts are in `src/scripts/`, and how
//! each shell is made to read them, in [`injection`].

mod injection;

use std::hash::{BuildHasher, Hash, Hasher, RandomState};
use std::path::{Path, PathBuf};

/// The scripts, by their path under the folder they are written to.
const SCRIPTS: &[(&str, &str)] = &[
    ("bash/rc.bash", include_str!("scripts/bash/rc.bash")),
    ("zsh/.zshenv", include_str!("scripts/zsh/.zshenv")),
    ("zsh/.zshrc", include_str!("scripts/zsh/.zshrc")),
    ("fish/vendor_conf.d/telier.fish", include_str!("scripts/fish/vendor_conf.d/telier.fish")),
];

/// The variable that says to the scripts where the words are.
const RUN_VARIABLE: &str = "TELIER_RUN";

/// How to start the shell: its arguments and the variables to set, and the
/// file with the words, removed when this goes if the shell did not.
pub struct ShellStart {
    pub arguments: Vec<String>,
    pub variables: Vec<(String, String)>,
    pub words_file: WordsFile,
}

/// A file with the words of a program, removed when dropped.
pub struct WordsFile(PathBuf);

impl Drop for WordsFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// How to start `shell` (its path) so that it runs `words` at its first
/// prompt; `None` when telier has no integration for that shell, or the
/// files cannot be written.
pub fn run_at_first_prompt(shell: &str, words: &[String]) -> Option<ShellStart> {
    if words.is_empty() || words.iter().any(|word| word.contains('\0')) {
        return None;
    }
    let name = Path::new(shell).file_name()?.to_str()?;
    let kind = injection::kind_of(name)?;
    let folder = system_folders::runtime_folder().join("telier-shell");
    let scripts = written_scripts(&folder).map_err(|error| eprintln!("telier: shell integration: {error}")).ok()?;
    let words_file =
        write_words(&folder, words).map_err(|error| eprintln!("telier: shell integration: {error}")).ok()?;
    let (arguments, mut variables) = injection::start(kind, &scripts, &|name| std::env::var(name).ok());
    variables.push((RUN_VARIABLE.to_string(), words_file.0.to_string_lossy().into_owned()));
    Some(ShellStart { arguments, variables, words_file })
}

/// The folder with the scripts as this program has them, written if it is
/// not there yet; its name changes with them.
fn written_scripts(folder: &Path) -> std::io::Result<PathBuf> {
    let mut hasher = std::hash::DefaultHasher::new();
    SCRIPTS.hash(&mut hasher);
    let scripts = folder.join(format!("scripts-{:016x}", hasher.finish()));
    if scripts.is_dir() {
        return Ok(scripts);
    }
    system_folders::make_private_folder(folder)?;
    // Written apart and moved whole, so that a panel starting at the same
    // time never finds them half written.
    let unfinished = folder.join(format!("unfinished-{:016x}", random()));
    for (path, text) in SCRIPTS {
        let file = unfinished.join(path);
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(file, text)?;
    }
    match std::fs::rename(&unfinished, &scripts) {
        Err(_) if scripts.is_dir() => {
            let _ = std::fs::remove_dir_all(&unfinished);
            Ok(scripts)
        }
        result => result.map(|_| scripts),
    }
}

/// Writes the words, each ended by a NUL, in a new file of `folder`.
fn write_words(folder: &Path, words: &[String]) -> std::io::Result<WordsFile> {
    system_folders::make_private_folder(folder)?;
    let path = folder.join(format!("run-{:016x}", random()));
    std::fs::write(&path, words_bytes(words))?;
    Ok(WordsFile(path))
}

fn words_bytes(words: &[String]) -> Vec<u8> {
    words.iter().flat_map(|word| word.bytes().chain([0])).collect()
}

fn random() -> u64 {
    RandomState::new().hash_one((std::process::id(), std::time::SystemTime::now()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_word_ends_with_a_nul_and_empty_ones_stay() {
        let words = ["printf", "", "a b"].map(String::from);
        assert_eq!(words_bytes(&words), b"printf\0\0a b\0");
    }

    #[test]
    fn no_start_without_words_or_with_a_nul_in_one() {
        assert!(run_at_first_prompt("bash", &[]).is_none());
        assert!(run_at_first_prompt("bash", &["a\0b".to_string()]).is_none());
        assert!(run_at_first_prompt("tcsh", &["htop".to_string()]).is_none());
    }
}
