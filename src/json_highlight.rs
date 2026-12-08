use std::ops::Range;
use std::rc::Rc;

use gpui::{rgb, Context, FontWeight, HighlightStyle, SharedString, Window};
use gpui_base::input::{
    EditorState, FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter,
    InputHighlighterFactory, Rope, RopeExt as _,
};

use crate::theme as colors;

pub const JSON_LANGUAGE: &str = "json";

const STRING: u32 = 0xa9d2b7;
const NUMBER: u32 = 0x8fc4e8;
const LITERAL: u32 = 0xc5a8e0;
const PUNCTUATION: u32 = 0x8f8a93;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TokenKind {
    Key,
    String,
    Number,
    Literal,
    Punctuation,
}

struct Span {
    start: usize,
    end: usize,
    kind: TokenKind,
}

pub struct JsonHighlighter {
    text: Rope,
}

impl Default for JsonHighlighter {
    fn default() -> Self {
        Self { text: Rope::new() }
    }
}

impl JsonHighlighter {
    fn tokenize(text: &str, offset: usize) -> Vec<Span> {
        let bytes = text.as_bytes();
        let mut spans = Vec::new();
        let mut index = 0;
        while index < bytes.len() {
            match bytes[index] {
                b'"' => {
                    let start = index;
                    index += 1;
                    while index < bytes.len() {
                        match bytes[index] {
                            b'\\' => index = (index + 2).min(bytes.len()),
                            b'"' => {
                                index += 1;
                                break;
                            }
                            _ => index += 1,
                        }
                    }
                    let mut next = index;
                    while next < bytes.len() && bytes[next].is_ascii_whitespace() {
                        next += 1;
                    }
                    let kind = if next < bytes.len() && bytes[next] == b':' {
                        TokenKind::Key
                    } else {
                        TokenKind::String
                    };
                    spans.push(Span {
                        start: offset + start,
                        end: offset + index,
                        kind,
                    });
                }
                b'-' | b'0'..=b'9' => {
                    let start = index;
                    index += 1;
                    while index < bytes.len()
                        && matches!(bytes[index], b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')
                    {
                        index += 1;
                    }
                    spans.push(Span {
                        start: offset + start,
                        end: offset + index,
                        kind: TokenKind::Number,
                    });
                }
                b't' | b'f' | b'n' => {
                    let literal: &[u8] = match bytes[index] {
                        b't' => b"true",
                        b'f' => b"false",
                        _ => b"null",
                    };
                    let end = index + literal.len();
                    if end <= bytes.len()
                        && &bytes[index..end] == literal
                        && bytes
                            .get(end)
                            .is_none_or(|byte| !byte.is_ascii_alphanumeric())
                    {
                        spans.push(Span {
                            start: offset + index,
                            end: offset + end,
                            kind: TokenKind::Literal,
                        });
                        index = end;
                    } else {
                        index += 1;
                    }
                }
                b'{' | b'}' | b'[' | b']' | b':' | b',' => {
                    spans.push(Span {
                        start: offset + index,
                        end: offset + index + 1,
                        kind: TokenKind::Punctuation,
                    });
                    index += 1;
                }
                _ => index += 1,
            }
        }
        spans
    }

    fn styles_for(&self, range: &Range<usize>) -> Vec<(Range<usize>, HighlightStyle)> {
        if range.start >= range.end || range.end > self.text.len() {
            return vec![(range.clone(), HighlightStyle::default())];
        }

        let first_line = self.text.offset_to_point(range.start).row;
        let last_line = self
            .text
            .offset_to_point((range.end - 1).min(self.text.len() - 1))
            .row;
        let start = self.text.line_start_offset(first_line);
        let spans = Self::tokenize(
            &self.text.slice_lines(first_line..last_line + 1).to_string(),
            start,
        );

        let mut styles = Vec::new();
        let mut cursor = range.start;
        let first = spans.partition_point(|span| span.end <= range.start);
        for span in &spans[first..] {
            if span.start >= range.end {
                break;
            }
            let start = span.start.max(range.start);
            let end = span.end.min(range.end);
            if start >= end {
                continue;
            }
            if start > cursor {
                styles.push((cursor..start, HighlightStyle::default()));
            }
            styles.push((start..end, style(span.kind)));
            cursor = end;
        }
        if cursor < range.end {
            styles.push((cursor..range.end, HighlightStyle::default()));
        }
        styles
    }
}

fn style(kind: TokenKind) -> HighlightStyle {
    let color = match kind {
        TokenKind::Key => colors::accent(),
        TokenKind::String => STRING,
        TokenKind::Number => NUMBER,
        TokenKind::Literal => LITERAL,
        TokenKind::Punctuation => PUNCTUATION,
    };
    let mut style = HighlightStyle {
        color: Some(rgb(color).into()),
        ..Default::default()
    };
    if kind == TokenKind::Key {
        style.font_weight = Some(FontWeight::MEDIUM);
    }
    style
}

impl InputHighlighter for JsonHighlighter {
    fn language(&self) -> SharedString {
        JSON_LANGUAGE.into()
    }

    fn update(
        &mut self,
        _: Option<InputEdit>,
        text: &Rope,
        _: bool,
        _: &mut Window,
        _: &mut Context<EditorState>,
    ) {
        self.text = text.clone();
    }

    fn styles(
        &self,
        range: &Range<usize>,
        _: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        self.styles_for(range)
    }

    fn fold_ranges(&self, _: &Rope) -> Vec<FoldRange> {
        Vec::new()
    }
}

pub fn highlighter_factory() -> InputHighlighterFactory {
    Rc::new(|language: &str| {
        language
            .eq_ignore_ascii_case(JSON_LANGUAGE)
            .then(|| Box::new(JsonHighlighter::default()) as Box<dyn InputHighlighter>)
    })
}

#[cfg(test)]
mod tests {
    use super::{JsonHighlighter, TokenKind};

    #[test]
    fn classifies_json_tokens() {
        let source = r#"{"name":"node","enabled":true,"port":443}"#;
        let spans = JsonHighlighter::tokenize(source, 0);
        let kinds: Vec<_> = spans
            .iter()
            .map(|span| (&source[span.start..span.end], span.kind))
            .collect();

        assert_eq!(
            kinds,
            vec![
                ("{", TokenKind::Punctuation),
                ("\"name\"", TokenKind::Key),
                (":", TokenKind::Punctuation),
                ("\"node\"", TokenKind::String),
                (",", TokenKind::Punctuation),
                ("\"enabled\"", TokenKind::Key),
                (":", TokenKind::Punctuation),
                ("true", TokenKind::Literal),
                (",", TokenKind::Punctuation),
                ("\"port\"", TokenKind::Key),
                (":", TokenKind::Punctuation),
                ("443", TokenKind::Number),
                ("}", TokenKind::Punctuation),
            ]
        );
    }

    #[test]
    fn styles_cover_the_requested_range() {
        let highlighter = JsonHighlighter {
            text: r#"{"key": 12}"#.into(),
        };
        let styles = highlighter.styles_for(&(0..12));

        let mut cursor = 0;
        for (range, _) in &styles {
            assert_eq!(range.start, cursor);
            cursor = range.end;
        }
        assert_eq!(cursor, 12);
    }

    #[test]
    fn styles_only_scan_the_visible_lines() {
        let mut text = String::from("{\n");
        for index in 0..20_000 {
            text.push_str(&format!("\"key{index}\": \"value{index}\",\n"));
        }
        text.push('}');
        let second_line_start = text.find("key1\"").unwrap() - 1;
        let second_line_end = text[second_line_start..]
            .find('\n')
            .map(|offset| second_line_start + offset + 1)
            .unwrap();
        let highlighter = JsonHighlighter { text: text.into() };
        let styles = highlighter.styles_for(&(second_line_start..second_line_end));

        assert!(styles.iter().any(|(_, style)| style.font_weight.is_some()));
        assert_eq!(styles.first().unwrap().0.start, second_line_start);
        assert_eq!(styles.last().unwrap().0.end, second_line_end);
    }
}
