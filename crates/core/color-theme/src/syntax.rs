//! The colours of code: what each part of a program, or of a document, is
//! painted with, from the terminal's colours of the theme.

use crate::Palette;

/// What a piece of code is, for its colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SyntaxInk {
    Plain,
    Comment,
    /// Keywords and what declares (`fn`, `let`, `if`).
    Keyword,
    /// Strings and quoted text.
    Quoted,
    /// Numbers and named constants (`true`, `None`).
    Constant,
    Function,
    Type,
    /// The tags of markup and the keys of data.
    Tag,
    Heading,
    Emphasis,
    Link,
}

impl Palette {
    /// The colour of `ink`: the terminal's colours, so that code looks as
    /// it does in a terminal with this theme.
    pub fn syntax(&self, ink: SyntaxInk) -> u32 {
        let [_, red, green, yellow, blue, magenta, cyan, ..] = self.ansi;
        match ink {
            SyntaxInk::Plain => self.foreground,
            SyntaxInk::Comment => self.dim,
            SyntaxInk::Keyword => magenta,
            SyntaxInk::Quoted => green,
            SyntaxInk::Constant | SyntaxInk::Emphasis => yellow,
            SyntaxInk::Function | SyntaxInk::Heading => blue,
            SyntaxInk::Type | SyntaxInk::Link => cyan,
            SyntaxInk::Tag => red,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{SyntaxInk, DARK};

    #[test]
    fn code_has_the_terminal_colours_and_comments_are_dim() {
        assert_eq!(DARK.syntax(SyntaxInk::Plain), DARK.foreground);
        assert_eq!(DARK.syntax(SyntaxInk::Comment), DARK.dim);
        assert_eq!(DARK.syntax(SyntaxInk::Quoted), DARK.ansi[2]);
    }
}
