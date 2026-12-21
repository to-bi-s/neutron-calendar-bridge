//! Calendar colours: Proton accepts only its own accent colours.
//!
//! Upstream: client/src/proton-calendar-api.ts `normalizeCalendarColor`; @proton/shared/lib/colors.ts (WebClients 01c27d31ba).

const ACCENT_COLOURS: [&str; 20] = [
    "#8080FF", "#DB60D6", "#EC3E7C", "#F78400", "#936D58", "#5252CC", "#A839A4", "#BA1E55", "#C44800", "#54473F", "#415DF0", "#179FD9", "#1DA583", "#3CBB3A", "#B4A40E",
    "#273EB2", "#0A77A6", "#0F735A", "#258723", "#807304",
];

/// `#RGB`, `#RRGGBB` or Calendar.app's `#RRGGBBAA` (the "#" may be missing).
fn rgb(text: &str) -> Option<[i32; 3]> {
    let text = text.trim();
    let hex = text.strip_prefix('#').unwrap_or(text);
    if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let digit = |at: usize, length: usize| i32::from_str_radix(&hex[at..at + length], 16).ok();
    match hex.len() {
        3 => Some([digit(0, 1)? * 17, digit(1, 1)? * 17, digit(2, 1)? * 17]),
        6 | 8 => Some([digit(0, 2)?, digit(2, 2)?, digit(4, 2)?]),
        _ => None,
    }
}

fn distance(a: [i32; 3], b: [i32; 3]) -> i32 {
    a.iter().zip(b).map(|(a, b)| (a - b).pow(2)).sum()
}

/// The nearest of Proton's colours; `None` when `wanted` is not a colour. 0.42.2: a new colour always changes the
/// calendar — when the nearest is the one it has (`current`), the next one is taken, unless it was hardly changed.
pub fn proton_colour(wanted: &str, current: Option<&str>) -> Option<&'static str> {
    let wanted = rgb(wanted)?;
    let mut ranked: Vec<(i32, &str)> = ACCENT_COLOURS.iter().filter_map(|colour| Some((distance(rgb(colour)?, wanted), *colour))).collect();
    ranked.sort_by_key(|(distance, _)| *distance);
    match current.and_then(rgb) {
        Some(own) if distance(own, wanted) > 3 * 12 * 12 && rgb(ranked[0].1) == Some(own) => Some(ranked[1].1),
        _ => Some(ranked[0].1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// client/scripts/calendar-colours-test.ts
    #[test]
    fn a_new_colour_always_changes_the_calendar() {
        const ORANGE: &str = "#F78400";
        assert_eq!(proton_colour("#FFCC00FF", None), Some(ORANGE), "Calendar.app's yellow is closest to Proton's orange");
        assert_eq!(proton_colour("#FFCC00FF", Some("#5252CC")), Some(ORANGE), "on a calendar of another colour it becomes orange");
        assert!(proton_colour("#FFCC00FF", Some(ORANGE)).is_some_and(|colour| colour != ORANGE), "on an orange calendar it becomes the next closest, not orange again");
        assert_eq!(proton_colour("#f78400", Some(ORANGE)), Some(ORANGE), "the calendar's own colour keeps it");
        assert_eq!(proton_colour("#F98602FF", Some(ORANGE)), Some(ORANGE), "a colour nearly the same as its own keeps it (Calendar.app rounding)");
        assert_eq!(proton_colour("#FF2968FF", Some(ORANGE)), Some("#EC3E7C"), "a colour closest to another one: that one, as before");
        assert_eq!(proton_colour("#FFCC00", Some("not a colour")), Some(ORANGE), "an unreadable current colour changes nothing");
        assert_eq!(proton_colour("yellow", None), None, "not a colour: refused");
    }
}
