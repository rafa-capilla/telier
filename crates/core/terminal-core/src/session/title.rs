//! What the bar says of what the program calls itself.

/// The title a shell sets, `user@host:folder`, with only the folder's own
/// name (`user@host telier`); any other, as it is.
pub(super) fn shortened(title: String) -> String {
    shell_place(&title).unwrap_or(title)
}

fn shell_place(title: &str) -> Option<String> {
    let (who, folder) = title.split_once(':')?;
    let (user, host) = who.split_once('@')?;
    let is_word = |word: &str| !word.is_empty() && !word.contains(char::is_whitespace);
    let folder = folder.trim_start();
    if !is_word(user) || !is_word(host) || !folder.starts_with(['~', '/']) {
        return None;
    }
    let name = folder.trim_end_matches('/').rsplit('/').next().filter(|name| !name.is_empty());
    Some(format!("{who} {}", name.unwrap_or("/")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shell_says_only_its_folder() {
        let cases = [
            ("me@pc:~/projects/game", "me@pc game"),
            ("me@pc: ~/projects/my game/", "me@pc my game"),
            ("me@pc:~", "me@pc ~"),
            ("me@pc:/", "me@pc /"),
            ("me@pc:/usr", "me@pc usr"),
        ];
        for (title, shown) in cases {
            assert_eq!(shortened(title.into()), shown);
        }
    }

    #[test]
    fn other_titles_are_as_they_are() {
        for title in ["vim", "a: b", "mail me@pc:~/x", "me@pc:22", "@pc:~", "me@:~", "~/projects/game", ""] {
            assert_eq!(shortened(title.into()), title);
        }
    }
}
