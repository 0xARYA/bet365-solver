//! Lays the code out with oxc's own formatter, which wraps long lines.

use anyhow::{Result, anyhow};
use oxc::{allocator::Allocator, span::SourceType};
use oxc_formatter::{JsFormatOptions, Source};

pub fn format(code: &str) -> Result<String> {
    let allocator = Allocator::default();
    let source = Source::from_str(code, SourceType::script(), &allocator);

    let formatted = oxc_formatter::format(source, JsFormatOptions::default())
        .result
        .map_err(|error| anyhow!("formatting the output: {error}"))?;
    let printed = formatted
        .print()
        .map_err(|error| anyhow!("printing the output: {error}"))?;

    Ok(printed.into_code())
}
