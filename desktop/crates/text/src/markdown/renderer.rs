//! Turns the events of the Markdown parser into running text.

use pulldown_cmark::{CodeBlockKind, Event, Tag, TagEnd};

use super::html::strip_html_tags;
use super::inline::{
    append_segment, needs_space_between, normalize_inline_whitespace, simplify_inline_code,
    simplify_url_for_speech,
};
use super::words::{Mark, Words};
use super::{Display, Table};

pub(super) struct SpeechTextRenderer<'a> {
    words: Words<'a>,
    output: String,
    pending_breaks: usize,
    list_stack: Vec<ListContext>,
    link_stack: Vec<LinkContext>,
    image_stack: Vec<ImageContext>,
    quote_depth: usize,
    skip_code_block_depth: usize,
    is_indented: bool,
    table_cell_index: usize,
    /// Their places count what is not space, the only thing [`Self::finish`] changes.
    tables: Vec<Table>,
    table_start: usize,
    /// Set when the previous event was raw text: whether it ended in whitespace.
    prev_text_trailing_ws: Option<bool>,
}

struct ListContext {
    next_index: Option<u64>,
}

struct LinkContext {
    destination: String,
    text: String,
}

#[derive(Default)]
struct ImageContext {
    alt_text: String,
}

/// The hyphen of an amount is its sign ("-5 °C"), and not a bullet.
fn without_bullet(line: &str) -> &str {
    let text = line.trim_start_matches(['•', '◦', '▪', '-', '*']);
    match line.get(..line.len() - text.len()) {
        Some(marks) if marks.ends_with('-') && is_amount(text) => {
            line.get(marks.len() - 1..).unwrap_or(text)
        }
        _ => text,
    }
}

fn is_amount(text: &str) -> bool {
    text.starts_with(|ch: char| ch.is_ascii_digit())
        || text
            .trim_start_matches(|ch: char| ch.is_ascii_uppercase())
            .starts_with(['$', '€', '£'])
}

impl<'a> SpeechTextRenderer<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        Self {
            words: Words::of(text),
            output: String::new(),
            pending_breaks: 0,
            list_stack: Vec::new(),
            link_stack: Vec::new(),
            image_stack: Vec::new(),
            quote_depth: 0,
            skip_code_block_depth: 0,
            is_indented: false,
            table_cell_index: 0,
            tables: Vec::new(),
            table_start: 0,
            prev_text_trailing_ws: None,
        }
    }

    pub(super) fn handle_event(&mut self, event: Event<'_>) {
        let prev_text_trailing_ws = self.prev_text_trailing_ws.take();
        match event {
            Event::Start(tag) => self.start_tag(tag),
            Event::End(tag) => self.end_tag(tag),
            // pulldown-cmark splits text at smart quotes and entities, so keep the
            // source whitespace between adjacent text events instead of guessing.
            Event::Text(text) if self.is_indented => self.push_lines(&text),
            Event::Text(text) => {
                if self.skip_code_block_depth == 0 {
                    let join =
                        prev_text_trailing_ws.map(|ws| ws || text.starts_with(char::is_whitespace));
                    self.push_text_with_join(&text, join);
                }
                self.prev_text_trailing_ws = Some(if text.is_empty() {
                    prev_text_trailing_ws.unwrap_or(false)
                } else {
                    text.ends_with(char::is_whitespace)
                });
            }
            Event::InlineMath(text) | Event::DisplayMath(text) => {
                if self.skip_code_block_depth == 0 {
                    self.push_text(&text);
                }
            }
            Event::Code(code) => self.push_text(&simplify_inline_code(&code)),
            Event::Html(html) | Event::InlineHtml(html) => {
                if self.skip_code_block_depth == 0 {
                    self.push_text(&strip_html_tags(&html));
                }
            }
            Event::SoftBreak => self.push_space(),
            Event::HardBreak => self.push_block_break(),
            Event::Rule => {
                self.ensure_terminal_punctuation();
                self.push_block_break();
            }
            Event::TaskListMarker(checked) => {
                let mark = if checked { Mark::Done } else { Mark::NotDone };
                self.push_text(self.words.say(mark));
            }
            Event::FootnoteReference(name) => self.push_text(&normalize_inline_whitespace(&name)),
        }
    }

    fn start_tag(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Paragraph => {}
            Tag::Heading { .. } => self.push_block_break(),
            Tag::BlockQuote(_) => {
                self.push_block_break();
                if self.quote_depth == 0 {
                    self.push_text(self.words.say(Mark::Quote));
                }
                self.quote_depth += 1;
            }
            Tag::CodeBlock(CodeBlockKind::Indented) => {
                self.push_block_break();
                self.is_indented = true;
            }
            Tag::CodeBlock(CodeBlockKind::Fenced(_)) => {
                self.push_block_break();
                self.push_text(self.words.say(Mark::Code));
                self.push_block_break();
                self.skip_code_block_depth += 1;
            }
            Tag::List(start) => {
                self.push_block_break();
                self.list_stack.push(ListContext { next_index: start });
            }
            Tag::Item => {
                self.push_block_break();
                if let Some(list) = self.list_stack.last_mut()
                    && let Some(index) = list.next_index.as_mut()
                {
                    let current = *index;
                    *index += 1;
                    self.push_text(&format!("{current}."));
                }
            }
            Tag::Link { dest_url, .. } => {
                self.link_stack.push(LinkContext {
                    destination: dest_url.into_string(),
                    text: String::new(),
                });
            }
            Tag::Image { .. } => {
                self.image_stack.push(ImageContext::default());
            }
            Tag::Table(_) => self.push_block_break(),
            Tag::TableHead => {
                self.push_block_break();
                self.table_start = self.output.len();
            }
            Tag::TableRow => {
                self.push_block_break();
                let at = ink(&self.output);
                if let Some(table) = self.tables.last_mut() {
                    table.rows.push(at);
                }
                self.table_cell_index = 0;
            }
            Tag::TableCell => {
                if self.table_cell_index > 0 {
                    self.push_text(",");
                }
                self.table_cell_index += 1;
            }
            Tag::Emphasis
            | Tag::Strong
            | Tag::Strikethrough
            | Tag::FootnoteDefinition(_)
            | Tag::MetadataBlock(_) => {}
            _ => {}
        }
    }

    fn end_tag(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph => {
                self.ensure_terminal_punctuation();
                self.push_block_break();
            }
            TagEnd::Heading(_) => {
                self.ensure_terminal_punctuation();
                self.push_block_break();
            }
            TagEnd::BlockQuote(_) => {
                self.quote_depth = self.quote_depth.saturating_sub(1);
                self.ensure_terminal_punctuation();
                self.push_block_break();
            }
            TagEnd::CodeBlock if self.is_indented => self.is_indented = false,
            TagEnd::CodeBlock => {
                self.skip_code_block_depth = self.skip_code_block_depth.saturating_sub(1);
            }
            TagEnd::List(_) => {
                self.list_stack.pop();
                self.push_block_break();
            }
            TagEnd::Item => {
                self.ensure_terminal_punctuation();
                self.push_block_break();
            }
            TagEnd::Link => {
                if let Some(link) = self.link_stack.pop() {
                    let label = normalize_inline_whitespace(&link.text);
                    let spoken = if label.is_empty()
                        || normalize_inline_whitespace(&link.destination)
                            .eq_ignore_ascii_case(&label)
                    {
                        simplify_url_for_speech(&link.destination)
                    } else {
                        label
                    };
                    self.push_text(&spoken);
                }
            }
            TagEnd::Image => {
                if let Some(image) = self.image_stack.pop() {
                    let alt_text = normalize_inline_whitespace(&image.alt_text);
                    if !alt_text.is_empty() {
                        self.push_text(&alt_text);
                    }
                }
            }
            TagEnd::Table => self.push_block_break(),
            TagEnd::TableHead => {
                let names = self.output.get(self.table_start..).unwrap_or_default();
                self.tables.push(Table {
                    names: names.trim().to_owned(),
                    rows: Vec::new(),
                });
                self.push_block_break();
            }
            TagEnd::TableRow => {
                self.ensure_terminal_punctuation();
                self.push_block_break();
                self.table_cell_index = 0;
            }
            TagEnd::TableCell
            | TagEnd::Emphasis
            | TagEnd::Strong
            | TagEnd::Strikethrough
            | TagEnd::FootnoteDefinition
            | TagEnd::MetadataBlock(_) => {}
            _ => {}
        }
    }

    fn push_lines(&mut self, text: &str) {
        for line in text.lines() {
            self.push_text(without_bullet(line.trim_start()));
            self.ensure_terminal_punctuation();
            self.push_block_break();
        }
    }

    fn push_text(&mut self, text: &str) {
        self.push_text_with_join(text, None);
    }

    fn push_text_with_join(&mut self, text: &str, join: Option<bool>) {
        let normalized = normalize_inline_whitespace(text);
        if normalized.is_empty() {
            return;
        }

        if let Some(image) = self.image_stack.last_mut() {
            append_segment(&mut image.alt_text, &normalized, join);
            return;
        }

        if let Some(link) = self.link_stack.last_mut() {
            append_segment(&mut link.text, &normalized, join);
            return;
        }

        self.flush_breaks();

        if !self.output.is_empty()
            && join.unwrap_or_else(|| {
                needs_space_between(
                    self.output.chars().rev().nth(1),
                    self.output.chars().next_back(),
                    normalized.chars().next(),
                )
            })
        {
            self.output.push(' ');
        }
        self.output.push_str(&normalized);
    }

    fn push_space(&mut self) {
        if self.pending_breaks > 0
            || self.output.is_empty()
            || self.output.ends_with(char::is_whitespace)
        {
            return;
        }
        self.output.push(' ');
    }

    fn push_block_break(&mut self) {
        if self.output.trim().is_empty() {
            return;
        }
        self.pending_breaks = self.pending_breaks.max(2);
    }

    fn flush_breaks(&mut self) {
        if self.pending_breaks == 0 {
            return;
        }

        self.output.truncate(self.output.trim_end().len());
        if self.output.is_empty() {
            self.pending_breaks = 0;
            return;
        }

        for _ in 0..self.pending_breaks {
            self.output.push('\n');
        }
        self.pending_breaks = 0;
    }

    fn ensure_terminal_punctuation(&mut self) {
        if self.output.trim().is_empty() {
            return;
        }

        self.output.truncate(self.output.trim_end().len());

        let Some(last) = self.output.chars().next_back() else {
            return;
        };

        if matches!(last, '.' | '!' | '?' | ':' | ';' | '…') {
            return;
        }

        self.output.push('.');
    }

    pub(super) fn finish(mut self) -> Display {
        self.ensure_terminal_punctuation();

        let mut result = String::new();
        let mut blank_line_count = 0usize;

        for line in self.output.lines().map(str::trim) {
            if line.is_empty() {
                blank_line_count += 1;
                if blank_line_count > 1 {
                    continue;
                }
            } else {
                blank_line_count = 0;
            }

            if !result.is_empty() {
                result.push('\n');
            }
            result.push_str(line);
        }

        let text = result.trim().to_string();
        let places: Vec<usize> = text
            .char_indices()
            .filter(|(_, c)| !c.is_whitespace())
            .map(|(at, _)| at)
            .collect();
        for table in &mut self.tables {
            table.rows = (table.rows.iter())
                .filter_map(|&row| places.get(row).copied())
                .collect();
        }
        self.tables
            .retain(|table| table.names.contains(char::is_alphanumeric));
        Display {
            text,
            tables: self.tables,
        }
    }
}

fn ink(text: &str) -> usize {
    text.chars().filter(|c| !c.is_whitespace()).count()
}
