//! Reading the site's answers: only what is looked at is kept, and looking never fails loudly.
//!
//! An answer is up to a megabyte, and nine tenths of it are menus, buttons and numbers for the
//! site's own statistics. Those are read past, so that they take no memory.

use std::fmt;

use serde::de::{DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::Value;

/// What nothing here reads. Menus alone are two thirds of a list of songs.
const LEFT_OUT: [&str; 11] = [
    "menu",
    "trackingParams",
    "clickTrackingParams",
    "loggingContext",
    "loggingDirectives",
    "serviceTrackingParams",
    "accessibility",
    "accessibilityPlayData",
    "accessibilityPauseData",
    "serviceEndpoints",
    "frameworkUpdates",
];

/// Reads an answer. The library ends this at 128 values inside each other, so no answer can use
/// up the stack.
pub(crate) fn read(answer: &[u8]) -> Result<Value, serde_json::Error> {
    let mut from = serde_json::Deserializer::from_slice(answer);
    let value = Lean.deserialize(&mut from)?;
    from.end()?;
    Ok(value)
}

struct Lean;

impl<'a> DeserializeSeed<'a> for Lean {
    type Value = Value;

    fn deserialize<D: Deserializer<'a>>(self, from: D) -> Result<Value, D::Error> {
        from.deserialize_any(self)
    }
}

impl<'a> Visitor<'a> for Lean {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("JSON")
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_bool<E>(self, value: bool) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_i64<E>(self, value: i64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_u64<E>(self, value: u64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_f64<E>(self, value: f64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_str<E>(self, value: &str) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_string<E>(self, value: String) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_seq<A: SeqAccess<'a>>(self, mut items: A) -> Result<Value, A::Error> {
        let mut list = Vec::new();
        while let Some(item) = items.next_element_seed(Self)? {
            list.push(item);
        }
        Ok(Value::Array(list))
    }

    fn visit_map<A: MapAccess<'a>>(self, mut fields: A) -> Result<Value, A::Error> {
        let mut map = serde_json::Map::new();
        while let Some(name) = fields.next_key::<String>()? {
            if LEFT_OUT.contains(&name.as_str()) {
                fields.next_value::<IgnoredAny>()?;
            } else {
                map.insert(name, fields.next_value_seed(Self)?);
            }
        }
        Ok(Value::Object(map))
    }
}

/// What is at a place such as `title/runs/0/text`.
pub(crate) fn at<'a>(from: &'a Value, place: &str) -> Option<&'a Value> {
    place.split('/').try_fold(from, |value, step| match value {
        Value::Object(fields) => fields.get(step),
        Value::Array(items) => items.get(step.parse::<usize>().ok()?),
        _ => None,
    })
}

/// The text at a place, if it is one and says something.
pub(crate) fn text<'a>(from: &'a Value, place: &str) -> Option<&'a str> {
    at(from, place)?.as_str().filter(|text| !text.is_empty())
}

/// The list at a place, empty if there is none.
pub(crate) fn list<'a>(from: &'a Value, place: &str) -> &'a [Value] {
    at(from, place)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// A text that the site gives in pieces, the `runs` at this place.
pub(crate) fn whole(from: &Value, place: &str) -> String {
    let pieces = list(from, place).iter();
    pieces.filter_map(|run| text(run, "text")).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn what_nobody_reads_is_left_out_wherever_it_is() {
        let answer = json!({
            "menu": {"items": [1, 2]},
            "rows": [{"trackingParams": "x", "title": "So What", "at": 1.5, "on": true}, null, -3],
        });
        let read = read(answer.to_string().as_bytes()).unwrap();
        let wanted = json!({"rows": [{"title": "So What", "at": 1.5, "on": true}, null, -3]});
        assert_eq!(read, wanted);
    }

    #[test]
    fn an_answer_that_is_none_is_an_error() {
        let deep = "[".repeat(100_000);
        for wrong in ["", "{", "<html>", "{} {}", "{\"menu\":", &deep] {
            assert!(read(wrong.as_bytes()).is_err());
        }
    }

    #[test]
    fn a_place_that_is_not_there_is_nothing() {
        let value =
            json!({"title": {"runs": [{"text": "Blue"}, {}, {"text": " Train"}]}, "no": ""});
        assert_eq!(text(&value, "title/runs/0/text"), Some("Blue"));
        assert_eq!(whole(&value, "title/runs"), "Blue Train");
        for place in [
            "title/runs/3/text",
            "title/runs/x",
            "title/0",
            "no",
            "",
            "title/runs/0",
        ] {
            assert_eq!(text(&value, place), None, "{place}");
        }
        assert_eq!(list(&value, "title"), [] as [Value; 0]);
    }
}
