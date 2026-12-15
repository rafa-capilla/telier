//! Choosing a media type among some, as OPCP matches them: what is wanted is
//! media ranges (`image/png`, `image/*`, `*/*`), case aside, and what there is
//! is media types, their parameters aside.

use opcp_core::media::{MediaRange, MediaType};

/// The first of `offered` that `wanted` takes: the ranges of `wanted` in
/// order, the first one that takes one of `offered` deciding; the first of
/// `offered` without `wanted`. What does not parse takes nothing and is not
/// taken.
pub fn first_taken<'offered, Offered>(wanted: &[String], offered: Offered) -> Option<&'offered str>
where
    Offered: IntoIterator<Item = &'offered str> + Clone,
{
    if wanted.is_empty() {
        return offered.into_iter().next();
    }
    let mut ranges = wanted.iter().filter_map(|range| MediaRange::parse(range.trim()).ok());
    ranges.find_map(|range| {
        offered
            .clone()
            .into_iter()
            .find(|media_type| MediaType::parse(media_type.trim()).is_ok_and(|parsed| range.matches(&parsed)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn taken<'offered>(wanted: &[&str], offered: &[&'offered str]) -> Option<&'offered str> {
        let wanted: Vec<String> = wanted.iter().map(|range| range.to_string()).collect();
        first_taken(&wanted, offered.iter().copied())
    }

    #[test]
    fn ranges_in_the_order_wanted() {
        let offered = ["text/plain", "image/png"];
        assert_eq!(taken(&["image/png", "text/plain"], &offered), Some("image/png"));
        assert_eq!(taken(&["image/*"], &offered), Some("image/png"));
        assert_eq!(taken(&["*/*"], &offered), Some("text/plain"));
        assert_eq!(taken(&["Image/PNG"], &offered), Some("image/png"));
        assert_eq!(taken(&["application/pdf"], &offered), None);
        assert_eq!(taken(&[], &offered), Some("text/plain"));
        assert_eq!(taken(&[], &[]), None);
    }

    #[test]
    fn parameters_and_what_does_not_parse() {
        assert_eq!(taken(&["text/plain"], &["text/plain;charset=utf-8"]), Some("text/plain;charset=utf-8"));
        assert_eq!(taken(&["text/*"], &["TARGETS", "UTF8_STRING", "text/plain"]), Some("text/plain"));
        assert_eq!(taken(&["not a range", "image/png"], &["image/png"]), Some("image/png"));
    }
}
