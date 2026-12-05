use ariadne::{Config, IndexType, Label, Report, ReportKind, Source};
use std::fmt;
use std::ops::Range;

pub type Span = Range<usize>;

#[derive(Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: &'static str,
    pub message: String,
    pub span: Span,
}

impl Diagnostic {
    /// Codes starting with `W` are warnings: the program is still accepted.
    /// Every other code is an error (`docs/errors.md`).
    pub fn is_error(&self) -> bool {
        !self.code.starts_with('W')
    }

    /// `"error"` or `"warning"`, as printed before the code.
    pub fn severity(&self) -> &'static str {
        if self.is_error() { "error" } else { "warning" }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}[{}]: {} (at bytes {}..{})",
            self.severity(),
            self.code,
            self.message,
            self.span.start,
            self.span.end
        )
    }
}

pub fn render(diagnostic: &Diagnostic, file_name: &str, source: &str, color: bool) -> String {
    let span = (file_name, diagnostic.span.clone());
    // Our spans count bytes; ariadne counts characters unless told otherwise.
    let config = Config::default()
        .with_color(color)
        .with_index_type(IndexType::Byte);
    let mut out = Vec::new();
    let kind = if diagnostic.is_error() {
        ReportKind::Error
    } else {
        ReportKind::Warning
    };
    Report::build(kind, span.clone())
        .with_config(config)
        .with_code(diagnostic.code)
        .with_message(&diagnostic.message)
        .with_label(Label::new(span).with_message(&diagnostic.message))
        .finish()
        .write((file_name, Source::from(source)), &mut out)
        .expect("writing to a Vec cannot fail");
    String::from_utf8(out).expect("ariadne writes UTF-8")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_shows_code_message_and_span() {
        let d = Diagnostic {
            code: "E0102",
            message: "kind mismatch".to_string(),
            span: 10..15,
        };
        assert_eq!(
            d.to_string(),
            "error[E0102]: kind mismatch (at bytes 10..15)"
        );
    }

    #[test]
    fn w_codes_are_warnings() {
        let w = Diagnostic {
            code: "W0101",
            message: "kinds lost".to_string(),
            span: 0..1,
        };
        assert!(!w.is_error());
        assert_eq!(w.to_string(), "warning[W0101]: kinds lost (at bytes 0..1)");
        assert!(render(&w, "a.fcd", "x", false).contains("Warning"));
    }
}
