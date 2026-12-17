//! Text of 1.12 to 1.19: plain strings to JSON text components, sign lines, book pages.

use crate::text::json_string;

/// `LegacyComponentDataFixUtils.createTextComponentJson`: `{"text":"…"}` as Gson's stable
/// string.
pub(super) fn plain_json(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 11);
    out.push_str("{\"text\":");
    json_string(text, &mut out);
    out.push('}');
    out
}

#[cfg(test)]
mod tests {
    use super::plain_json;

    #[test]
    fn plain() {
        assert_eq!(
            plain_json("a\"b\\c\n\u{1}"),
            r#"{"text":"a\"b\\c\n\u0001"}"#
        );
    }
}
