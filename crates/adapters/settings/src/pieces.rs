//! Pieces that can be swapped: the terminal's engine and keyboard, the
//! host's clipboard… Each kind of piece is a trait with a list of
//! implementations by name, and the user picks one per kind in the
//! configuration. This is the common part: choosing from a list.

/// The piece to use from `list`: the one asked for if there is one by that
/// name, otherwise the first. Says why when it cannot honour the choice.
/// `kind` names the kind of piece in that message ("terminal engine"…).
pub fn choose<'a, T>(kind: &str, list: &'a [(&'a str, T)], wanted: Option<&str>) -> (&'a str, &'a T, Option<String>) {
    let (name, open) =
        list.first().map(|(piece_name, piece)| (*piece_name, piece)).expect("at least one piece of each kind");
    match wanted {
        None => (name, open, None),
        Some(wanted_name) => match list.iter().find(|(piece_name, _)| *piece_name == wanted_name) {
            Some((piece_name, piece)) => (piece_name, piece, None),
            None => {
                let known: Vec<&str> = list.iter().map(|(piece_name, _)| *piece_name).collect();
                (name, open, Some(format!("no {kind} '{wanted_name}' (there is {}); using {name}", known.join(", "))))
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choosing() {
        let list = [("a", 1), ("b", 2)];
        assert_eq!(choose("engine", &list, None), ("a", &1, None));
        assert_eq!(choose("engine", &list, Some("b")), ("b", &2, None));
        let (name, _, why) = choose("terminal keys", &list, Some("zz"));
        assert_eq!(name, "a");
        assert!(why.unwrap().contains("no terminal keys 'zz'"));
    }
}
