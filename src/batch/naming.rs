//! One output leaf. Text inserted from the source name is never evaluated.
use super::{local, Checked, Deserialize, Serialize};

const PATTERN: &str =
    "Use plain text or {name}, {n}, {width}, {height}. Enter the name without .png.";
const INVALID: &str =
    "Choose a shorter Windows filename without paths, trailing spaces or reserved names.";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Template {
    pattern: String,
    position: u8,
}

pub(super) fn requested<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<Option<Template>, D::Error> {
    Template::deserialize(input).map(Some)
}

impl Template {
    pub fn render(&self, stem: &str, width: u32, height: u32) -> Checked<String> {
        if !(1..=16).contains(&self.position)
            || self.pattern.trim() != self.pattern
            || !(1..=128).contains(&self.pattern.encode_utf16().count())
            || self.pattern.to_ascii_lowercase().ends_with(".png")
        {
            return Err(PATTERN);
        }
        let mut output = String::new();
        let mut rest = self.pattern.as_str();
        while let Some(at) = rest.find(['{', '}']) {
            output.push_str(&rest[..at]);
            rest = rest[at..].strip_prefix('{').ok_or(PATTERN)?;
            let (token, tail) = rest.split_once('}').ok_or(PATTERN)?;
            match token {
                "name" => output.push_str(stem),
                "n" => output.push_str(&format!("{:02}", self.position)),
                "width" => output.push_str(&width.to_string()),
                "height" => output.push_str(&height.to_string()),
                _ => return Err(PATTERN),
            }
            rest = tail;
        }
        output.push_str(rest);
        if output.encode_utf16().count() > 251 || !local::index_name(&output) {
            return Err(INVALID);
        }
        output.push_str(".png");
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(pattern: &str, position: u8) -> Checked<String> {
        Template {
            pattern: pattern.into(),
            position,
        }
        .render("été.{n}", 96, 64)
    }

    #[test]
    fn order_dimensions_and_unicode_are_literal() {
        assert_eq!(
            name("图-{n}-{name}-{width}x{height}", 2).unwrap(),
            "图-02-été.{n}-96x64.png"
        );
        assert_eq!(name("reference {n}", 16).unwrap(), "reference 16.png");
        assert_eq!(name("poster", 1).unwrap(), "poster.png");
    }

    #[test]
    fn never_resolve_a_subpath_alias_or_unrecognised_expression() {
        for pattern in [
            "",
            " ",
            "name.",
            "CON",
            "LPT1.test",
            "a.png",
            "x.PNG",
            ".",
            "x/../y",
            r"..\x",
            r"C:\here",
            "stream:x",
            "a*",
            "X{n",
            "{name}}",
            "{{width}}",
            "{input}",
            "{n} ",
            "x\t",
            "x?",
        ] {
            assert!(name(pattern, 1).is_err(), "{pattern}");
        }
        assert!(name(&"🎞".repeat(65), 1).is_err());
        assert!(name("X", 0).is_err());
        assert!(name("X", 17).is_err());
        assert!(Template {
            pattern: "{name}-{n}".into(),
            position: 1
        }
        .render(&"y".repeat(250), 1, 1)
        .is_err());
    }
}
