use super::Profile;

pub(super) fn text_position(profile: &Profile, index: usize, units: usize) -> (i32, i32) {
    // Match PHP's truncation after division. A math expression can draw more units than length.
    let padding = i64::from(profile.text_left_padding);
    let remaining = i64::from(profile.width) - padding;
    let units = units.max(1) as i64;
    let left = (padding * units + index as i64 * remaining) / units;
    let top = if profile.margin_top == 0 {
        profile.height / profile.length.max(1)
    } else {
        profile.margin_top
    };
    (
        i32::try_from(left).unwrap_or(i32::MAX),
        i32::try_from(top).unwrap_or(i32::MAX),
    )
}
