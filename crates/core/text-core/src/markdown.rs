//! Markdown as blocks to show it formatted: headings, paragraphs, list
//! items, quotes, code, rules and table rows, each with its pieces of text
//! and how they look, and the line of the text where it starts.

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

/// How a piece of text looks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Look {
    pub strong: bool,
    pub emphasis: bool,
    pub code: bool,
    pub link: bool,
    pub struck: bool,
}

/// A piece of text that looks one way. A `\n` in it breaks the line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub look: Look,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockKind {
    /// Of level 1 to 6.
    Heading(u8),
    Paragraph,
    /// An item of a list, with its mark (`•`, `3.`).
    Item(String),
    /// Code, as it is written, in its lines.
    Code,
    Rule,
    /// A row of a table, each cell its pieces; the head's is `header`.
    TableRow {
        header: bool,
        cells: Vec<Vec<Run>>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub kind: BlockKind,
    pub runs: Vec<Run>,
    /// How deep in lists it is, from 0.
    pub depth: usize,
    /// How many quotes it is in.
    pub quotes: usize,
    /// The line of the text where it starts, from 0.
    pub line: usize,
}

/// The blocks of `text`.
pub fn blocks(text: &str) -> Vec<Block> {
    let line_starts: Vec<usize> =
        std::iter::once(0).chain(text.match_indices('\n').map(|(index, _)| index + 1)).collect();
    let line_of = |offset: usize| line_starts.partition_point(|start| *start <= offset).saturating_sub(1);
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut reading = Reading::default();
    for (event, range) in Parser::new_ext(text, options).into_offset_iter() {
        reading.event(event, line_of(range.start));
    }
    reading.blocks
}

#[derive(Default)]
struct Reading {
    blocks: Vec<Block>,
    /// The block being read, if any.
    open: Option<Block>,
    look: Look,
    /// The next number of each list it is in; `None` for marks.
    lists: Vec<Option<u64>>,
    quotes: usize,
}

impl Reading {
    fn start(&mut self, kind: BlockKind, line: usize) {
        self.close();
        let depth = self.lists.len().saturating_sub(1);
        self.open = Some(Block { kind, runs: Vec::new(), depth, quotes: self.quotes, line });
    }

    fn close(&mut self) {
        if let Some(block) = self.open.take() {
            let empty = block.runs.is_empty() && matches!(block.kind, BlockKind::Paragraph);
            if !empty {
                self.blocks.push(block);
            }
        }
    }

    fn text(&mut self, text: &str, look: Look, line: usize) {
        if self.open.is_none() {
            self.start(BlockKind::Paragraph, line);
        }
        let Some(block) = &mut self.open else { return };
        let runs = match &mut block.kind {
            BlockKind::TableRow { cells, .. } => match cells.last_mut() {
                Some(cell) => cell,
                None => return,
            },
            _ => &mut block.runs,
        };
        match runs.last_mut() {
            Some(last) if last.look == look => last.text.push_str(text),
            _ => runs.push(Run { text: text.to_string(), look }),
        }
    }

    fn event(&mut self, event: Event, line: usize) {
        match event {
            Event::Start(tag) => self.open_tag(tag, line),
            Event::End(tag) => self.close_tag(tag),
            Event::Text(text) => self.text(&text, self.look, line),
            Event::Code(text) => self.text(&text, Look { code: true, ..self.look }, line),
            Event::InlineHtml(text) | Event::Html(text) => self.text(&text, Look { code: true, ..self.look }, line),
            Event::SoftBreak => self.text(" ", self.look, line),
            Event::HardBreak => self.text("\n", self.look, line),
            Event::Rule => {
                self.start(BlockKind::Rule, line);
                self.close();
            }
            Event::TaskListMarker(done) => self.text(if done { "☑ " } else { "☐ " }, self.look, line),
            Event::FootnoteReference(name) => self.text(&format!("[{name}]"), self.look, line),
            Event::InlineMath(text) | Event::DisplayMath(text) => {
                self.text(&text, Look { code: true, ..self.look }, line)
            }
        }
    }

    fn open_tag(&mut self, tag: Tag, line: usize) {
        match tag {
            Tag::Heading { level, .. } => self.start(BlockKind::Heading(level as u8), line),
            // The first paragraph of an item is the item's.
            Tag::Paragraph => {
                let in_new_item = self
                    .open
                    .as_ref()
                    .is_some_and(|block| matches!(block.kind, BlockKind::Item(_)) && block.runs.is_empty());
                if !in_new_item {
                    self.start(BlockKind::Paragraph, line);
                }
            }
            Tag::List(first) => {
                self.close();
                self.lists.push(first);
            }
            Tag::Item => {
                let mark = match self.lists.last_mut() {
                    Some(Some(number)) => {
                        *number += 1;
                        format!("{}.", *number - 1)
                    }
                    _ => "•".to_string(),
                };
                self.start(BlockKind::Item(mark), line);
            }
            Tag::BlockQuote(_) => {
                self.close();
                self.quotes += 1;
            }
            Tag::CodeBlock(_) => self.start(BlockKind::Code, line),
            Tag::Table(_) => self.close(),
            Tag::TableHead => {
                self.start(BlockKind::TableRow { header: true, cells: Vec::new() }, line);
            }
            Tag::TableRow => self.start(BlockKind::TableRow { header: false, cells: Vec::new() }, line),
            Tag::TableCell => {
                if let Some(Block { kind: BlockKind::TableRow { cells, .. }, .. }) = &mut self.open {
                    cells.push(Vec::new());
                }
            }
            Tag::Emphasis => self.look.emphasis = true,
            Tag::Strong => self.look.strong = true,
            Tag::Strikethrough => self.look.struck = true,
            Tag::Link { .. } => self.look.link = true,
            Tag::Image { .. } => self.text("[", self.look, line),
            _ => {}
        }
    }

    fn close_tag(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Heading(_) | TagEnd::Paragraph | TagEnd::Item | TagEnd::CodeBlock | TagEnd::TableRow => {
                self.close()
            }
            TagEnd::TableHead => self.close(),
            TagEnd::List(_) => {
                self.close();
                self.lists.pop();
            }
            TagEnd::BlockQuote(_) => {
                self.close();
                self.quotes = self.quotes.saturating_sub(1);
            }
            TagEnd::Emphasis => self.look.emphasis = false,
            TagEnd::Strong => self.look.strong = false,
            TagEnd::Strikethrough => self.look.struck = false,
            TagEnd::Link => self.look.link = false,
            TagEnd::Image => self.text("]", self.look, 0),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(block: &Block) -> String {
        block.runs.iter().map(|run| run.text.as_str()).collect()
    }

    #[test]
    fn headings_paragraphs_and_their_lines() {
        let found = blocks("# Title\n\nSome *words* and **more**\nhere.\n");
        assert_eq!(found.len(), 2);
        assert_eq!((&found[0].kind, texts(&found[0]), found[0].line), (&BlockKind::Heading(1), "Title".into(), 0));
        assert_eq!(texts(&found[1]), "Some words and more here.");
        assert_eq!(found[1].line, 2);
        assert!(found[1].runs[1].look.emphasis && found[1].runs[3].look.strong);
    }

    #[test]
    fn list_items_have_their_marks_and_depth() {
        let found = blocks("- one\n  1. inner\n  2. next\n- two\n");
        let items: Vec<(String, usize, String)> = found
            .iter()
            .map(|block| match &block.kind {
                BlockKind::Item(mark) => (mark.clone(), block.depth, texts(block)),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            items,
            [
                ("•".into(), 0, "one".into()),
                ("1.".into(), 1, "inner".into()),
                ("2.".into(), 1, "next".into()),
                ("•".into(), 0, "two".into())
            ]
        );
    }

    #[test]
    fn code_quotes_rules_and_tables() {
        let found = blocks("> quoted\n\n```\nlet a;\nlet b;\n```\n\n---\n\n| a | b |\n|---|---|\n| 1 | `2` |\n");
        assert_eq!((found[0].quotes, texts(&found[0])), (1, "quoted".into()));
        assert_eq!((&found[1].kind, texts(&found[1])), (&BlockKind::Code, "let a;\nlet b;\n".into()));
        assert_eq!(found[2].kind, BlockKind::Rule);
        let BlockKind::TableRow { header: true, cells } = &found[3].kind else { panic!("{:?}", found[3]) };
        assert_eq!(cells.len(), 2);
        let BlockKind::TableRow { header: false, cells } = &found[4].kind else { panic!("{:?}", found[4]) };
        assert!(cells[1][0].look.code);
        assert_eq!(found[4].line, 11);
    }

    #[test]
    fn inline_code_and_links_look_their_way() {
        let found = blocks("Run `cargo` from [here](x).");
        assert!(found[0].runs[1].look.code);
        assert!(found[0].runs[3].look.link);
    }
}
