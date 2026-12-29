// Imports
use crate::strokes::codeblock::CodeBlock;
use crate::strokes::textstroke::TextStyle;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename = "codeblock_config")]
pub struct CodeBlockConfig {
    /// The language and whether line numbers are shown.
    #[serde(rename = "code_block")]
    pub code_block: CodeBlock,
    #[serde(rename = "font_size")]
    pub font_size: f64,
    #[serde(rename = "text_width")]
    text_width: f64,
}

impl Default for CodeBlockConfig {
    fn default() -> Self {
        Self {
            code_block: CodeBlock::default(),
            font_size: Self::FONT_SIZE_DEFAULT,
            text_width: Self::TEXT_WIDTH_DEFAULT,
        }
    }
}

impl CodeBlockConfig {
    pub const FONT_SIZE_DEFAULT: f64 = 16.;
    pub const TEXT_WIDTH_DEFAULT: f64 = 500.;
    pub const TEXT_WIDTH_MIN: f64 = 100.;

    pub fn text_width(&self) -> f64 {
        self.text_width
    }

    pub fn set_text_width(&mut self, text_width: f64) {
        self.text_width = text_width.max(Self::TEXT_WIDTH_MIN);
    }

    /// The text style for new code blocks.
    pub fn text_style(&self) -> TextStyle {
        let mut text_style = TextStyle::default();
        text_style.font_family = String::from(CodeBlock::FONT_FAMILY);
        text_style.font_size = self.font_size;
        text_style.font_weight = piet::FontWeight::REGULAR.to_raw();
        text_style.set_max_width(Some(self.text_width));
        text_style
    }
}
