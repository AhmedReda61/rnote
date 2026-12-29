// Imports
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// The programming language of a code block, used for syntax highlighting.
///
/// To add a language: add a variant, list it in [Self::ALL] and fill in the match arms below.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "code_language")]
pub enum CodeLanguage {
    #[serde(rename = "cpp")]
    Cpp,
    #[serde(rename = "java")]
    Java,
    #[serde(rename = "python")]
    Python,
    #[serde(rename = "bash")]
    Bash,
    #[serde(rename = "javascript")]
    JavaScript,
}

impl Default for CodeLanguage {
    fn default() -> Self {
        Self::Cpp
    }
}

impl CodeLanguage {
    /// All languages, in the order they are presented in the UI.
    pub const ALL: [Self; 5] = [
        Self::Cpp,
        Self::Java,
        Self::Python,
        Self::Bash,
        Self::JavaScript,
    ];

    /// The display name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Cpp => "C++",
            Self::Java => "Java",
            Self::Python => "Python",
            Self::Bash => "Bash",
            Self::JavaScript => "JavaScript / TypeScript",
        }
    }

    fn keywords(self) -> &'static [&'static str] {
        match self {
            Self::Cpp => &[
                "alignas",
                "alignof",
                "auto",
                "bool",
                "break",
                "case",
                "catch",
                "char",
                "char8_t",
                "char16_t",
                "char32_t",
                "class",
                "co_await",
                "co_return",
                "co_yield",
                "concept",
                "const",
                "const_cast",
                "consteval",
                "constexpr",
                "constinit",
                "continue",
                "decltype",
                "default",
                "delete",
                "do",
                "double",
                "dynamic_cast",
                "else",
                "enum",
                "explicit",
                "export",
                "extern",
                "false",
                "final",
                "float",
                "for",
                "friend",
                "goto",
                "if",
                "inline",
                "int",
                "long",
                "mutable",
                "namespace",
                "new",
                "noexcept",
                "nullptr",
                "operator",
                "override",
                "private",
                "protected",
                "public",
                "register",
                "reinterpret_cast",
                "requires",
                "return",
                "short",
                "signed",
                "sizeof",
                "static",
                "static_assert",
                "static_cast",
                "struct",
                "switch",
                "template",
                "this",
                "thread_local",
                "throw",
                "true",
                "try",
                "typedef",
                "typeid",
                "typename",
                "union",
                "unsigned",
                "using",
                "virtual",
                "void",
                "volatile",
                "wchar_t",
                "while",
            ],
            Self::Java => &[
                "abstract",
                "assert",
                "boolean",
                "break",
                "byte",
                "case",
                "catch",
                "char",
                "class",
                "const",
                "continue",
                "default",
                "do",
                "double",
                "else",
                "enum",
                "extends",
                "false",
                "final",
                "finally",
                "float",
                "for",
                "goto",
                "if",
                "implements",
                "import",
                "instanceof",
                "int",
                "interface",
                "long",
                "native",
                "new",
                "null",
                "package",
                "permits",
                "private",
                "protected",
                "public",
                "record",
                "return",
                "sealed",
                "short",
                "static",
                "strictfp",
                "super",
                "switch",
                "synchronized",
                "this",
                "throw",
                "throws",
                "transient",
                "true",
                "try",
                "var",
                "void",
                "volatile",
                "while",
                "yield",
            ],
            Self::Python => &[
                "False", "None", "True", "and", "as", "assert", "async", "await", "break", "case",
                "class", "continue", "def", "del", "elif", "else", "except", "finally", "for",
                "from", "global", "if", "import", "in", "is", "lambda", "match", "nonlocal", "not",
                "or", "pass", "raise", "return", "self", "try", "while", "with", "yield",
            ],
            Self::Bash => &[
                "alias", "break", "case", "cd", "continue", "declare", "do", "done", "echo",
                "elif", "else", "esac", "eval", "exec", "exit", "export", "false", "fi", "for",
                "function", "if", "in", "local", "printf", "read", "readonly", "return", "select",
                "set", "shift", "source", "then", "trap", "true", "unset", "until", "while",
            ],
            Self::JavaScript => &[
                "abstract",
                "any",
                "as",
                "async",
                "await",
                "boolean",
                "break",
                "case",
                "catch",
                "class",
                "const",
                "continue",
                "debugger",
                "declare",
                "default",
                "delete",
                "do",
                "else",
                "enum",
                "export",
                "extends",
                "false",
                "finally",
                "for",
                "from",
                "function",
                "get",
                "if",
                "implements",
                "import",
                "in",
                "instanceof",
                "interface",
                "keyof",
                "let",
                "namespace",
                "never",
                "new",
                "null",
                "number",
                "of",
                "private",
                "protected",
                "public",
                "readonly",
                "return",
                "satisfies",
                "set",
                "static",
                "string",
                "super",
                "switch",
                "this",
                "throw",
                "true",
                "try",
                "type",
                "typeof",
                "undefined",
                "unknown",
                "var",
                "void",
                "while",
                "with",
                "yield",
            ],
        }
    }

    fn uses_hash_comments(self) -> bool {
        matches!(self, Self::Python | Self::Bash)
    }

    fn is_ident_byte(self, byte: u8) -> bool {
        byte.is_ascii_alphanumeric()
            || byte == b'_'
            || (byte == b'$' && matches!(self, Self::JavaScript | Self::Java))
    }

    fn is_operator_byte(self, byte: u8) -> bool {
        match self {
            // Most characters are usually part of arguments and paths
            Self::Bash => b"=|&<>!".contains(&byte),
            _ => b"+-*/%=<>!&|^~?".contains(&byte),
        }
    }

    /// Find the end of the string literal that starts at the given index.
    fn string_end(self, bytes: &[u8], start: usize) -> usize {
        let quote = bytes[start];
        let has_triple_quotes = match self {
            Self::Python => true,
            Self::Java => quote == b'"',
            _ => false,
        };
        let triple = [quote; 3];
        let delimiter: &[u8] = if has_triple_quotes && bytes[start..].starts_with(&triple) {
            &triple
        } else {
            &triple[..1]
        };
        let multiline = delimiter.len() == 3 || self == Self::Bash || quote == b'`';
        let has_escapes = !(self == Self::Bash && quote == b'\'');

        let mut i = start + delimiter.len();
        while i < bytes.len() {
            if bytes[i] == b'\\' && has_escapes {
                i += 2;
            } else if bytes[i..].starts_with(delimiter) {
                return i + delimiter.len();
            } else if bytes[i] == b'\n' && !multiline {
                return i;
            } else {
                i += 1;
            }
        }
        bytes.len()
    }

    /// Split the code into colored byte ranges, sorted and without overlaps.
    ///
    /// Everything that is not covered is regular text.
    pub fn highlight(self, code: &str) -> Vec<(Range<usize>, piet::Color)> {
        let bytes = code.as_bytes();
        let find_end = |start: usize, pred: &dyn Fn(u8) -> bool| {
            bytes[start..]
                .iter()
                .position(|&b| !pred(b))
                .map_or(bytes.len(), |n| start + n)
        };
        let is_ident = |b: u8| self.is_ident_byte(b);

        let mut tokens = Vec::new();
        let mut i = 0;

        // All token boundaries are next to ascii characters, so they are always valid char boundaries.
        while i < bytes.len() {
            let rest = &bytes[i..];
            let prev = i.checked_sub(1).map(|p| bytes[p]);

            let (end, color) = match bytes[i] {
                // Comments
                b'#' if self.uses_hash_comments()
                    && (self != Self::Bash || prev.is_none_or(|b| b.is_ascii_whitespace())) =>
                {
                    (find_end(i, &|b| b != b'\n'), Some(CodeBlock::COMMENT_COLOR))
                }
                b'/' if !self.uses_hash_comments() && rest.starts_with(b"//") => {
                    (find_end(i, &|b| b != b'\n'), Some(CodeBlock::COMMENT_COLOR))
                }
                b'/' if !self.uses_hash_comments() && rest.starts_with(b"/*") => (
                    code[i + 2..].find("*/").map_or(bytes.len(), |n| i + n + 4),
                    Some(CodeBlock::COMMENT_COLOR),
                ),
                // Preprocessor directives
                b'#' if self == Self::Cpp => {
                    (find_end(i + 1, &is_ident), Some(CodeBlock::KEYWORD_COLOR))
                }
                // Included headers
                b'<' if self == Self::Cpp
                    && code[code[..i].rfind('\n').map_or(0, |n| n + 1)..i]
                        .trim()
                        .eq("#include") =>
                {
                    let end = find_end(i, &|b| b != b'>' && b != b'\n');
                    let end = if bytes.get(end) == Some(&b'>') {
                        end + 1
                    } else {
                        end
                    };
                    (end, Some(CodeBlock::STRING_COLOR))
                }
                // Strings
                b'"' | b'\'' => (self.string_end(bytes, i), Some(CodeBlock::STRING_COLOR)),
                b'`' if self == Self::JavaScript => {
                    (self.string_end(bytes, i), Some(CodeBlock::STRING_COLOR))
                }
                // A backslash outside of strings escapes the next character in bash
                b'\\' if self == Self::Bash && rest.get(1).is_some_and(u8::is_ascii) => {
                    (i + 2, None)
                }
                // Variables
                b'$' if self == Self::Bash => {
                    let end = match rest.get(1) {
                        Some(b'{') => find_end(i + 1, &|b| b != b'}' && b != b'\n'),
                        Some(b'#' | b'?' | b'@' | b'*' | b'!' | b'$' | b'-') => i + 2,
                        _ => find_end(i + 1, &is_ident),
                    };
                    // include the closing brace
                    let end = if bytes.get(end) == Some(&b'}') && rest.get(1) == Some(&b'{') {
                        end + 1
                    } else {
                        end
                    };
                    (end, Some(CodeBlock::VARIABLE_COLOR))
                }
                // Annotations and decorators
                b'@' if self != Self::Cpp && self != Self::Bash => {
                    (find_end(i + 1, &is_ident), Some(CodeBlock::FUNCTION_COLOR))
                }
                // Numbers
                b if b.is_ascii_digit() => (
                    find_end(i, &|b| {
                        b.is_ascii_alphanumeric()
                            || b == b'_'
                            || b == b'.'
                            || (b == b'\'' && self == Self::Cpp)
                    }),
                    Some(CodeBlock::NUMBER_COLOR),
                ),
                // Identifiers
                b if is_ident(b) => {
                    let end = find_end(i, &is_ident);
                    let ident = &code[i..end];
                    let color = if self.keywords().contains(&ident) {
                        Some(CodeBlock::KEYWORD_COLOR)
                    } else if bytes.get(end) == Some(&b'(') {
                        Some(CodeBlock::FUNCTION_COLOR)
                    } else if b.is_ascii_uppercase() && self != Self::Bash {
                        Some(CodeBlock::TYPE_COLOR)
                    } else {
                        None
                    };
                    (end, color)
                }
                b if self.is_operator_byte(b) => (i + 1, Some(CodeBlock::OPERATOR_COLOR)),
                _ => (i + 1, None),
            };

            if let Some(color) = color {
                tokens.push((i..end, color));
            }
            i = end;
        }

        tokens
    }
}

/// Marks a text stroke as code block and holds its options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename = "code_block")]
pub struct CodeBlock {
    #[serde(rename = "language")]
    pub language: CodeLanguage,
    #[serde(rename = "line_numbers")]
    pub line_numbers: bool,
}

impl Default for CodeBlock {
    fn default() -> Self {
        Self {
            language: CodeLanguage::default(),
            line_numbers: true,
        }
    }
}

impl CodeBlock {
    // The theme of the code blocks in Miro: Monokai colors on a dark blue background.
    pub const BACKGROUND_COLOR: piet::Color = piet::Color::rgb8(0x05, 0x00, 0x38);
    pub const LINE_NUMBER_COLOR: piet::Color = piet::Color::rgb8(0x69, 0x66, 0x88);
    pub const TEXT_COLOR: piet::Color = piet::Color::rgb8(0xff, 0xff, 0xff);
    const COMMENT_COLOR: piet::Color = piet::Color::rgb8(0x82, 0x92, 0xa2);
    const KEYWORD_COLOR: piet::Color = piet::Color::rgb8(0x66, 0xd9, 0xef);
    const OPERATOR_COLOR: piet::Color = piet::Color::rgb8(0xf9, 0x26, 0x72);
    const STRING_COLOR: piet::Color = piet::Color::rgb8(0xe6, 0xdb, 0x74);
    const NUMBER_COLOR: piet::Color = piet::Color::rgb8(0xae, 0x81, 0xff);
    const FUNCTION_COLOR: piet::Color = piet::Color::rgb8(0xa6, 0xe2, 0x2e);
    const TYPE_COLOR: piet::Color = piet::Color::rgb8(0xa6, 0xe2, 0x2e);
    const VARIABLE_COLOR: piet::Color = piet::Color::rgb8(0xfd, 0x97, 0x1f);

    /// The font family of code blocks.
    pub const FONT_FAMILY: &'static str = "Roboto Mono";
    /// The font family followed by its fallbacks, the first one that is installed gets used.
    ///
    /// Relies on Pango, which accepts a list of families.
    const FONT_FAMILIES: &'static str =
        "Roboto Mono,Cascadia Mono,Consolas,DejaVu Sans Mono,monospace";

    /// The corner radius, relative to the font size.
    const CORNER_RADIUS: f64 = 0.6;
    /// The space between the line numbers and the text, relative to the font size.
    const LINE_NUMBER_SPACING: f64 = 2.5;
    /// The number of spaces that are inserted with the tab key.
    pub const INDENT: &'static str = "    ";

    /// The font family to use for display.
    pub fn font_family() -> piet::FontFamily {
        piet::FontFamily::new_unchecked(Self::FONT_FAMILIES)
    }

    pub fn corner_radius(self, font_size: f64) -> f64 {
        font_size * Self::CORNER_RADIUS
    }

    /// The space between the line numbers and the text.
    pub fn line_number_spacing(self, font_size: f64) -> f64 {
        font_size * Self::LINE_NUMBER_SPACING
    }

    /// The padding between the content and the edges of the block.
    pub fn padding(self, font_size: f64) -> f64 {
        font_size * 1.5
    }

    /// The width left of the text that is reserved for the line numbers.
    ///
    /// Fits one digit as in Miro, larger numbers extend into the padding.
    pub fn gutter_width(self, font_size: f64) -> f64 {
        if self.line_numbers {
            self.line_number_spacing(font_size) + font_size * 0.6
        } else {
            0.0
        }
    }

    /// The offset from the upper left corner of the block to the upper left corner of the text.
    pub fn text_offset(self, font_size: f64) -> na::Vector2<f64> {
        let padding = self.padding(font_size);
        na::vector![padding + self.gutter_width(font_size), padding]
    }

    /// The text for a new line that keeps the indentation of the line the given index is in.
    pub fn newline_text(code: &str, index: usize) -> String {
        let line_start = code[..index].rfind('\n').map_or(0, |i| i + 1);
        let indent = code[line_start..index]
            .chars()
            .take_while(|c| matches!(c, ' ' | '\t'));
        std::iter::once('\n').chain(indent).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(language: CodeLanguage, code: &str) -> Vec<(&str, piet::Color)> {
        language
            .highlight(code)
            .into_iter()
            .map(|(range, color)| (&code[range], color))
            .collect()
    }

    #[test]
    fn highlights_cpp() {
        assert_eq!(
            tokens(
                CodeLanguage::Cpp,
                "#include <a>\nint main() { return 1'000 < a; } // é"
            ),
            vec![
                ("#include", CodeBlock::KEYWORD_COLOR),
                ("<a>", CodeBlock::STRING_COLOR),
                ("int", CodeBlock::KEYWORD_COLOR),
                ("main", CodeBlock::FUNCTION_COLOR),
                ("return", CodeBlock::KEYWORD_COLOR),
                ("1'000", CodeBlock::NUMBER_COLOR),
                ("<", CodeBlock::OPERATOR_COLOR),
                ("// é", CodeBlock::COMMENT_COLOR),
            ]
        );
    }

    #[test]
    fn highlights_strings() {
        // escaped quotes stay in the string, unterminated strings end with the line
        assert_eq!(
            tokens(CodeLanguage::Java, "\"a\\\"b\" 'c\nint"),
            vec![
                ("\"a\\\"b\"", CodeBlock::STRING_COLOR),
                ("'c", CodeBlock::STRING_COLOR),
                ("int", CodeBlock::KEYWORD_COLOR),
            ]
        );
        // multi-line strings
        assert_eq!(
            tokens(CodeLanguage::Python, "\"\"\"a\n'b\"\"\" # c"),
            vec![
                ("\"\"\"a\n'b\"\"\"", CodeBlock::STRING_COLOR),
                ("# c", CodeBlock::COMMENT_COLOR),
            ]
        );
        assert_eq!(
            tokens(CodeLanguage::JavaScript, "`a\n${b}` let"),
            vec![
                ("`a\n${b}`", CodeBlock::STRING_COLOR),
                ("let", CodeBlock::KEYWORD_COLOR),
            ]
        );
    }

    #[test]
    fn highlights_bash_variables() {
        assert_eq!(
            tokens(CodeLanguage::Bash, "echo $A ${B} $# a#b"),
            vec![
                ("echo", CodeBlock::KEYWORD_COLOR),
                ("$A", CodeBlock::VARIABLE_COLOR),
                ("${B}", CodeBlock::VARIABLE_COLOR),
                ("$#", CodeBlock::VARIABLE_COLOR),
            ]
        );
    }

    #[test]
    fn highlight_handles_incomplete_code() {
        let code = "é\"\\é /* # ${é '\\\n `@é 1é $é \"\"\" \\é \"\\";
        for language in CodeLanguage::ALL {
            // every prefix, as when typing
            for (end, _) in code.char_indices().chain([(code.len(), ' ')]) {
                let mut prev_end = 0;
                for (range, _) in language.highlight(&code[..end]) {
                    assert!(range.start >= prev_end && range.end > range.start);
                    // panics when not on char boundaries
                    let _ = &code[range.clone()];
                    prev_end = range.end;
                }
            }
        }
    }

    #[test]
    fn newline_keeps_indentation() {
        assert_eq!(CodeBlock::newline_text("a\n    b", 7), "\n    ");
        assert_eq!(CodeBlock::newline_text("a\n    b", 1), "\n");
        assert_eq!(CodeBlock::newline_text("    b", 2), "\n  ");
    }
}
