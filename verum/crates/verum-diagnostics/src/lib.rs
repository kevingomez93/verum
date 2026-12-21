//! Shared source coordinates and rendering for Verum frontend errors.

use std::{borrow::Cow, io, ops::Range};

use ariadne::{Config, IndexType, Label, Report, ReportKind, Source};

/// The driver assigns a distinct ID to each immutable source snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Span {
    file: FileId,
    start: usize,
    end: usize,
}

impl Span {
    pub fn file(self) -> FileId {
        self.file
    }

    pub fn range(self) -> Range<usize> {
        self.start..self.end
    }
}

pub struct SourceFile {
    id: FileId,
    text: String,
}

impl SourceFile {
    pub fn new(id: FileId, text: impl Into<String>) -> Self {
        Self {
            id,
            text: text.into(),
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Half-open byte range. Reject offsets inside a UTF-8 code point.
    pub fn span(&self, range: Range<usize>) -> Option<Span> {
        self.text.get(range.clone())?;
        Some(Span {
            file: self.id,
            start: range.start,
            end: range.end,
        })
    }

    pub fn slice(&self, span: Span) -> Option<&str> {
        if self.id != span.file {
            return None;
        }
        self.text.get(span.range())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: &'static str,
    pub span: Span,
    pub message: Cow<'static, str>,
    pub help: &'static str,
}

/// Index the file once for the whole batch. Ariadne converts byte offsets
/// to one-based line and scalar positions, including after multibyte text.
pub fn write_errors(
    writer: &mut impl io::Write,
    name: &str,
    file: &SourceFile,
    errors: &[Diagnostic],
) -> io::Result<()> {
    // Neutralize terminal escape bytes without changing source coordinates.
    let mut display = file.text().replace('\x1b', "?");
    // Ariadne otherwise attaches EOF to the preceding line when the source
    // ends with a line terminator. A display-only space anchors the empty line.
    if display.ends_with(['\r', '\n', '\x0b', '\x0c', '\u{85}', '\u{2028}', '\u{2029}']) {
        display.push(' ');
    }
    let source = Source::from(display);
    let config = Config::default()
        .with_color(false)
        .with_index_type(IndexType::Byte);
    for error in errors {
        if file.slice(error.span).is_none() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid diagnostic span",
            ));
        }
        let location = (name, error.span.range());
        Report::build(ReportKind::Error, location.clone())
            .with_config(config)
            .with_code(error.code)
            .with_message(&error.message)
            .with_label(Label::new(location).with_message(error.help))
            .finish()
            .write((name, &source), &mut *writer)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spans_validate_utf8_endpoints_and_file_identity() {
        let file = SourceFile::new(FileId(1), "π!");
        let pi = file.span(0..2).unwrap();
        assert_eq!(pi.file(), FileId(1));
        assert_eq!(file.slice(pi), Some("π"));
        assert_eq!(file.slice(file.span(3..3).unwrap()), Some(""));
        assert!(file.span(0..1).is_none());
        assert!(file.span(1..2).is_none());
        assert!(file.span(2..4).is_none());
        assert!(SourceFile::new(FileId(2), "pi").slice(pi).is_none());
    }

    #[test]
    fn render_uses_scalar_columns_and_crlf_lines() {
        let file = SourceFile::new(FileId(0), "abc\r\nπ🍎?");
        let error = Diagnostic {
            span: file.span(11..12).unwrap(),
            code: "E0001",
            message: "unexpected character".into(),
            help: "remove it",
        };
        let mut output = Vec::new();
        write_errors(&mut output, "a.vrm", &file, &[error]).unwrap();
        let rendered = String::from_utf8(output).unwrap();
        assert!(rendered.contains("a.vrm:2:3"), "{rendered}");
        assert!(rendered.contains("E0001"));
        assert!(rendered.contains("remove it"));
    }

    #[test]
    fn eof_after_final_line_break_points_to_next_line() {
        for ending in ["\n", "\r\n", "\r", "\u{2028}"] {
            let file = SourceFile::new(FileId(0), format!("fn π() {{{ending}"));
            let end = file.text().len();
            let error = Diagnostic {
                span: file.span(end..end).unwrap(),
                code: "E0101",
                message: "expected '}'".into(),
                help: "close this block",
            };
            let mut output = Vec::new();
            write_errors(&mut output, "eof.vrm", &file, &[error]).unwrap();
            let rendered = String::from_utf8(output).unwrap();
            assert!(rendered.contains("eof.vrm:2:1"), "{rendered}");
        }
    }
}
