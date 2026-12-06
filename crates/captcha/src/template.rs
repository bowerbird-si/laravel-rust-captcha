//! HTML shared by the template integrations.

use crate::html::{escape, img_tag};

pub(crate) fn keyed_field(img: &str, key_field: &str, key: &str) -> Option<String> {
    if !img.starts_with("data:image/") || !crate::challenge::is_id(key) {
        return None;
    }
    Some(format!(
        "{}<input type=\"hidden\" name=\"{}\" value=\"{}\">",
        img_tag(img, []),
        escape(key_field),
        escape(key)
    ))
}
