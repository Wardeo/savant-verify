use std::fmt;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// A citation as it arrived from the model.
///
/// Line numbers may be JSON numbers or numeric strings. Missing values are
/// defaulted so a single malformed citation does not sink the whole reply.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawCitation {
    #[serde(default)]
    pub file: String,
    #[serde(default, deserialize_with = "deserialize_usize")]
    pub line_start: usize,
    #[serde(default, deserialize_with = "deserialize_usize")]
    pub line_end: usize,
    #[serde(default)]
    pub quote: String,
}

/// One item from the model, with every field optional.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawItem {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub subject: Option<String>,
    #[serde(default)]
    pub source: Option<RawCitation>,
    #[serde(default)]
    pub verdict: Option<String>,
    #[serde(default)]
    pub evidence: Vec<RawCitation>,
    #[serde(default)]
    pub explanation: Option<String>,
    #[serde(default)]
    pub missing_evidence: Option<String>,
}

/// The top-level reply object.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawReply {
    #[serde(default)]
    pub items: Vec<RawItem>,
    #[serde(default)]
    pub coverage_notes: Option<String>,
}

/// Why a reply could not be turned into [`RawReply`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// No `{...}` object could be found in the reply.
    NoJsonObject,
    /// A candidate object existed but was not valid JSON.
    InvalidJson(String),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::NoJsonObject => f.write_str("no JSON object found in reply"),
            ParseError::InvalidJson(message) => write!(f, "invalid JSON reply: {message}"),
        }
    }
}

impl std::error::Error for ParseError {}

/// Parse a model reply.
///
/// Accepts a bare object, an object inside a Markdown fence, or the outermost
/// `{...}` span in surrounding prose.
pub fn parse_reply(content: &str) -> Result<RawReply, ParseError> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Err(ParseError::NoJsonObject);
    }

    let mut last_error = None;
    for candidate in candidates(trimmed) {
        match serde_json::from_str::<Value>(candidate) {
            Ok(value) => match raw_reply_from_value(value) {
                Ok(reply) => return Ok(reply),
                Err(error) => last_error = Some(error),
            },
            Err(error) => {
                last_error = Some(ParseError::InvalidJson(error.to_string()));
            }
        }
    }

    Err(last_error.unwrap_or(ParseError::NoJsonObject))
}

fn candidates(text: &str) -> Vec<&str> {
    let mut out = vec![text];
    if let Some(fenced) = extract_fenced(text) {
        if !out.contains(&fenced) {
            out.push(fenced);
        }
    }
    if let Some(span) = outermost_object(text) {
        if !out.contains(&span) {
            out.push(span);
        }
    }
    out
}

fn extract_fenced(text: &str) -> Option<&str> {
    let open = text.find("```")?;
    let after_open = &text[open.saturating_add(3)..];
    let after_language = after_open.strip_prefix("json").unwrap_or(after_open);
    let after_newline = after_language.trim_start_matches(['\r', '\n']);
    let close = after_newline.find("```")?;
    Some(after_newline[..close].trim())
}

fn outermost_object(text: &str) -> Option<&str> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    if end > start {
        Some(&text[start..=end])
    } else {
        None
    }
}

fn raw_reply_from_value(value: Value) -> Result<RawReply, ParseError> {
    let object = value
        .as_object()
        .ok_or_else(|| ParseError::InvalidJson("reply is not a JSON object".to_string()))?;

    let items = object
        .get("items")
        .and_then(Value::as_array)
        .map(|values| values.iter().filter_map(raw_item_from_value).collect())
        .unwrap_or_default();
    let coverage_notes = object
        .get("coverage_notes")
        .and_then(Value::as_str)
        .map(str::to_owned);

    Ok(RawReply {
        items,
        coverage_notes,
    })
}

fn raw_item_from_value(value: &Value) -> Option<RawItem> {
    let object = value.as_object()?;
    let evidence = object
        .get("evidence")
        .and_then(Value::as_array)
        .map(|values| values.iter().filter_map(raw_citation_from_value).collect())
        .unwrap_or_default();

    Some(RawItem {
        id: string_field(object, "id"),
        subject: string_field(object, "subject"),
        source: object.get("source").and_then(raw_citation_from_value),
        verdict: string_field(object, "verdict"),
        evidence,
        explanation: string_field(object, "explanation"),
        missing_evidence: string_field(object, "missing_evidence"),
    })
}

fn raw_citation_from_value(value: &Value) -> Option<RawCitation> {
    let object = value.as_object()?;
    Some(RawCitation {
        file: string_field(object, "file").unwrap_or_default(),
        line_start: object
            .get("line_start")
            .and_then(value_to_usize)
            .unwrap_or(0),
        line_end: object.get("line_end").and_then(value_to_usize).unwrap_or(0),
        quote: string_field(object, "quote").unwrap_or_default(),
    })
}

fn string_field(object: &serde_json::Map<String, Value>, key: &str) -> Option<String> {
    object.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn value_to_usize(value: &Value) -> Option<usize> {
    if let Some(number) = value.as_u64() {
        return usize::try_from(number).ok();
    }
    if let Some(text) = value.as_str() {
        return text.trim().parse::<usize>().ok();
    }
    None
}

fn deserialize_usize<'de, D>(deserializer: D) -> Result<usize, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(value.and_then(|value| value_to_usize(&value)).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_string_line_numbers_are_accepted() {
        let reply = parse_reply(
            r#"{"items":[{"id":"C1","source":{"file":"F1","line_start":"2","line_end":2,"quote":"abcdefgh"}}]}"#,
        )
        .expect("reply should parse");

        let source = reply.items[0].source.as_ref().expect("source should exist");
        assert_eq!(source.line_start, 2);
        assert_eq!(source.line_end, 2);
    }

    #[test]
    fn fenced_reply_is_parsed() {
        let reply = parse_reply("```json\n{\"items\":[]}\n```").expect("fenced reply");
        assert!(reply.items.is_empty());
    }

    #[test]
    fn outermost_object_is_used() {
        let reply = parse_reply("prefix {\"items\":[]} suffix").expect("span reply");
        assert!(reply.items.is_empty());
    }

    #[test]
    fn one_bad_item_does_not_sink_the_parse() {
        let reply =
            parse_reply(r#"{"items":[{"id":"C1"},7,{"id":"C2"}]}"#).expect("tolerant parse");
        assert_eq!(reply.items.len(), 2);
        assert_eq!(reply.items[0].id.as_deref(), Some("C1"));
        assert_eq!(reply.items[1].id.as_deref(), Some("C2"));
    }
}
