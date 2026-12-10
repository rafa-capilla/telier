//! Colouring code by its syntax, with syntect and the grammars of bat
//! (two-face): each line in pieces, each piece with what it is
//! ([`SyntaxInk`]), for the panels that show code.

use color_theme::SyntaxInk;
use std::collections::HashMap;
use std::path::Path;
use syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxReference, SyntaxSet};

/// A piece of a line: its characters from `start` to `end`, and what it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    pub start: usize,
    pub end: usize,
    pub ink: SyntaxInk,
}

/// What each scope of a grammar is, by the start of its name; the first
/// that a scope starts with, from the innermost scope out.
const INKS: &[(&str, SyntaxInk)] = &[
    ("comment", SyntaxInk::Comment),
    ("string", SyntaxInk::Quoted),
    ("markup.raw", SyntaxInk::Quoted),
    ("constant.numeric", SyntaxInk::Constant),
    ("constant.language", SyntaxInk::Constant),
    ("constant.character", SyntaxInk::Constant),
    ("constant.other", SyntaxInk::Constant),
    ("keyword", SyntaxInk::Keyword),
    ("storage", SyntaxInk::Keyword),
    ("entity.name.function", SyntaxInk::Function),
    ("support.function", SyntaxInk::Function),
    ("variable.function", SyntaxInk::Function),
    ("entity.name.type", SyntaxInk::Type),
    ("entity.name.class", SyntaxInk::Type),
    ("entity.name.struct", SyntaxInk::Type),
    ("entity.name.enum", SyntaxInk::Type),
    ("support.type", SyntaxInk::Type),
    ("support.class", SyntaxInk::Type),
    ("entity.name.tag", SyntaxInk::Tag),
    ("entity.other.attribute-name", SyntaxInk::Function),
    ("meta.mapping.key", SyntaxInk::Tag),
    ("markup.heading", SyntaxInk::Heading),
    ("entity.name.section", SyntaxInk::Heading),
    ("markup.bold", SyntaxInk::Emphasis),
    ("markup.italic", SyntaxInk::Emphasis),
    ("markup.underline.link", SyntaxInk::Link),
    ("markup.quote", SyntaxInk::Comment),
    ("punctuation.definition.list", SyntaxInk::Keyword),
];

/// The grammars, read once: reading them takes a moment.
pub struct Grammars {
    syntaxes: SyntaxSet,
}

impl Default for Grammars {
    fn default() -> Self {
        Grammars { syntaxes: two_face::syntax::extra_newlines() }
    }
}

impl Grammars {
    /// The grammar of the file at `path`, by its name or else by its first
    /// line (`#!/bin/sh`); none for plain text.
    fn grammar_of(&self, path: &Path, first_line: &str) -> Option<&SyntaxReference> {
        let by_name = path.file_name().and_then(|name| self.syntaxes.find_syntax_by_extension(&name.to_string_lossy()));
        let by_extension = || {
            let extension = path.extension()?.to_string_lossy();
            self.syntaxes.find_syntax_by_extension(&extension)
        };
        let found = by_name.or_else(by_extension).or_else(|| self.syntaxes.find_syntax_by_first_line(first_line))?;
        (found.name != self.syntaxes.find_syntax_plain_text().name).then_some(found)
    }
}

/// The colouring of a text, kept from line to line: each line starts where
/// the one before left the grammar, so it is read from the first line that
/// changed to the last one wanted.
pub struct Highlighter {
    grammars: std::rc::Rc<Grammars>,
    syntax_name: String,
    /// The lines coloured, as they were.
    lines: Vec<String>,
    pieces: Vec<Vec<Piece>>,
    /// Where the grammar is at the start of each line coloured, and after
    /// the last.
    states: Vec<(ParseState, ScopeStack)>,
    inks: HashMap<Scope, Option<SyntaxInk>>,
}

impl Highlighter {
    /// The colouring of the file at `path` that starts with `first_line`,
    /// if it has a grammar.
    pub fn for_file(grammars: std::rc::Rc<Grammars>, path: &Path, first_line: &str) -> Option<Self> {
        let syntax = grammars.grammar_of(path, first_line)?;
        let start = (ParseState::new(syntax), ScopeStack::new());
        let syntax_name = syntax.name.clone();
        Some(Highlighter {
            grammars,
            syntax_name,
            lines: Vec::new(),
            pieces: Vec::new(),
            states: vec![start],
            inks: HashMap::new(),
        })
    }

    /// The name of the grammar (`Rust`, `Markdown`).
    pub fn grammar(&self) -> &str {
        &self.syntax_name
    }

    /// The pieces of the lines of `lines` up to `last`, coloured again from
    /// the first that is not as it was.
    pub fn pieces(&mut self, lines: &[String], last: usize) -> &[Vec<Piece>] {
        let same = self.lines.iter().zip(lines).take_while(|(before, now)| before == now).count();
        self.lines.truncate(same);
        self.pieces.truncate(same);
        self.states.truncate(same + 1);
        let wanted = (last + 1).min(lines.len());
        for line in &lines[self.lines.len()..wanted.max(self.lines.len())] {
            let Some((mut parser, mut stack)) = self.states.last().cloned() else { break };
            let pieces = self.colour(line, &mut parser, &mut stack);
            self.lines.push(line.clone());
            self.pieces.push(pieces);
            self.states.push((parser, stack));
        }
        &self.pieces[..wanted.min(self.pieces.len())]
    }

    fn colour(&mut self, line: &str, parser: &mut ParseState, stack: &mut ScopeStack) -> Vec<Piece> {
        let with_end = format!("{line}\n");
        let Ok(operations) = parser.parse_line(&with_end, &self.grammars.syntaxes) else {
            return vec![Piece { start: 0, end: line.chars().count(), ink: SyntaxInk::Plain }];
        };
        let mut pieces: Vec<Piece> = Vec::new();
        let (mut byte, mut character) = (0, 0);
        let push = |pieces: &mut Vec<Piece>, until: usize, ink: SyntaxInk, byte: &mut usize, character: &mut usize| {
            let until = until.min(line.len());
            if until <= *byte {
                return;
            }
            let count = line[*byte..until].chars().count();
            match pieces.last_mut() {
                Some(last) if last.ink == ink => last.end += count,
                _ => pieces.push(Piece { start: *character, end: *character + count, ink }),
            }
            *byte = until;
            *character += count;
        };
        for (at, operation) in operations {
            let ink = self.ink_of(stack);
            push(&mut pieces, at, ink, &mut byte, &mut character);
            if stack.apply(&operation).is_err() {
                break;
            }
        }
        let ink = self.ink_of(stack);
        push(&mut pieces, line.len(), ink, &mut byte, &mut character);
        pieces
    }

    /// What the innermost scope that says it is.
    fn ink_of(&mut self, stack: &ScopeStack) -> SyntaxInk {
        for scope in stack.as_slice().iter().rev() {
            let ink = *self.inks.entry(*scope).or_insert_with(|| {
                let name = scope.build_string();
                INKS.iter().find(|(start, _)| name.starts_with(start)).map(|(_, ink)| *ink)
            });
            if let Some(ink) = ink {
                return ink;
            }
        }
        SyntaxInk::Plain
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    fn ink_at(pieces: &[Piece], column: usize) -> SyntaxInk {
        pieces
            .iter()
            .find(|piece| (piece.start..piece.end).contains(&column))
            .map_or(SyntaxInk::Plain, |piece| piece.ink)
    }

    #[test]
    fn a_file_has_its_grammar_by_its_name_or_its_first_line() {
        let grammars = Rc::new(Grammars::default());
        let grammar = |path: &str, first: &str| {
            Highlighter::for_file(grammars.clone(), Path::new(path), first).map(|found| found.grammar().to_string())
        };
        assert_eq!(grammar("main.rs", "").as_deref(), Some("Rust"));
        assert_eq!(grammar("app.ts", "").as_deref(), Some("TypeScript"));
        assert_eq!(grammar("Cargo.toml", "").as_deref(), Some("TOML"));
        assert_eq!(grammar("run", "#!sh").as_deref(), Some("Bourne Again Shell (bash)"));
        assert_eq!(grammar("notes.txt", "hello"), None);
    }

    #[test]
    fn code_is_coloured_by_what_each_piece_is() {
        let text = lines("// note\nfn main() { let name = \"x\"; }");
        let mut highlighter = Highlighter::for_file(Rc::new(Grammars::default()), Path::new("a.rs"), "").unwrap();
        let pieces = highlighter.pieces(&text, 1).to_vec();
        assert_eq!(ink_at(&pieces[0], 3), SyntaxInk::Comment);
        assert_eq!(ink_at(&pieces[1], 0), SyntaxInk::Keyword);
        assert_eq!(ink_at(&pieces[1], 4), SyntaxInk::Function);
        assert_eq!(ink_at(&pieces[1], 24), SyntaxInk::Quoted);
        assert_eq!(pieces[1].last().map(|piece| piece.end), Some(text[1].chars().count()));
    }

    #[test]
    fn a_change_colours_again_from_its_line() {
        let mut highlighter = Highlighter::for_file(Rc::new(Grammars::default()), Path::new("a.rs"), "").unwrap();
        highlighter.pieces(&lines("let a = 1;\nlet b = 2;"), 1);
        let pieces = highlighter.pieces(&lines("let a = 1;\n/* b\nc */"), 2).to_vec();
        assert_eq!(pieces.len(), 3);
        assert_eq!(ink_at(&pieces[2], 0), SyntaxInk::Comment);
    }

    #[test]
    fn only_the_lines_wanted_are_coloured() {
        let mut highlighter = Highlighter::for_file(Rc::new(Grammars::default()), Path::new("a.rs"), "").unwrap();
        assert_eq!(highlighter.pieces(&lines("a\nb\nc\nd"), 1).len(), 2);
        assert_eq!(highlighter.lines.len(), 2);
    }
}
