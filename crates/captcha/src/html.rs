//! Escaped HTML for `captcha_img` and `captcha_field`.

/// Escapes text for an HTML attribute value or element content.
#[must_use]
pub fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#039;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

/// Whether an attribute is an allowed presentation or accessibility attribute on the image.
#[must_use]
pub fn safe_attribute(name: &str) -> bool {
    matches!(
        name,
        "alt" | "class" | "id" | "title" | "width" | "height" | "loading" | "decoding" | "role"
    ) || name
        .strip_prefix("aria-")
        .is_some_and(|suffix| !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'))
}

/// `<img src="…" attrs…>`, with values escaped, unsafe names dropped and `alt="captcha"` added when the
/// caller gives no `alt`.
pub fn img_tag<'a, I>(src: &str, attrs: I) -> String
where
    I: IntoIterator<Item = (&'a str, &'a str)>,
{
    let mut tag = format!("<img src=\"{}\"", escape(src));
    let mut has_alt = false;
    for (name, value) in attrs {
        if !safe_attribute(name) {
            tracing::warn!(attribute = name, "captcha_img dropped an unsafe attribute");
            continue;
        }
        has_alt |= name == "alt";
        tag.push_str(&format!(" {name}=\"{}\"", escape(value)));
    }
    if !has_alt {
        tag.push_str(" alt=\"captcha\"");
    }
    tag.push('>');
    tag
}

#[cfg(test)]
mod tests {
    use super::{img_tag, safe_attribute};

    #[test]
    fn only_listed_attributes_and_lowercase_aria_names_are_allowed() {
        for name in [
            "alt",
            "class",
            "id",
            "title",
            "width",
            "height",
            "loading",
            "decoding",
            "role",
            "aria-label",
            "aria-role-description",
        ] {
            assert!(safe_attribute(name), "{name}");
        }
        for name in [
            "",
            "ALT",
            "Aria-label",
            "aria-",
            "aria-Label",
            "aria-label1",
            "aria-foo_bar",
            "src",
            "srcset",
            "style",
            "onload",
            "data-note",
            "form",
            "name",
            "referrerpolicy",
            "class x",
        ] {
            assert!(!safe_attribute(name), "{name}");
        }
    }

    #[test]
    fn escapes_and_filters_like_the_fixture() {
        let tag = img_tag(
            "http://localhost/captcha/flat?x",
            [
                ("src", "evil"),
                ("alt", "a\"b<c"),
                ("class", "x"),
                ("onerror", "alert(1)"),
            ],
        );
        assert_eq!(
            tag,
            "<img src=\"http://localhost/captcha/flat?x\" alt=\"a&quot;b&lt;c\" class=\"x\">"
        );
        assert_eq!(img_tag("/c", []), "<img src=\"/c\" alt=\"captcha\">");
    }
}
