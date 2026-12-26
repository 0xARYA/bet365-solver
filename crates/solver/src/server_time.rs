use std::ops::Range;

/// 2023 to 2033, in seconds: wide enough to last, narrow enough to miss other constants.
const PLAUSIBLE: Range<i64> = 1_700_000_000..2_000_000_000;

/// The server's clock, in seconds, written into a script when it was served. The script
/// falls back to it on pages without `WebsiteConfig.SERVER_TIME`; pass it as
/// [`PageState::server_time`](crate::PageState::server_time) there. It belongs to one
/// download, so it is not part of a [`Build`](crate::Build).
///
/// `None` when the script has no such value, or more than one candidate.
pub fn embedded_server_time(script: &str) -> Option<i64> {
    let is_in_word =
        |character: char| character.is_ascii_alphanumeric() || matches!(character, '_' | '$' | '.');
    let words = script.split(|character| !is_in_word(character));
    let mut times = words
        .filter_map(|word| word.parse().ok())
        .filter(|time| PLAUSIBLE.contains(time));

    let time = times.next()?;
    times.next().is_none().then_some(time)
}

#[cfg(test)]
mod tests {
    use super::embedded_server_time;

    #[test]
    fn only_a_lone_time_counts() {
        assert_eq!(
            embedded_server_time("a(['x',1800000000,'y'])"),
            Some(1_800_000_000)
        );
        assert_eq!(embedded_server_time("a('1800000000')"), Some(1_800_000_000));
        assert_eq!(embedded_server_time("a=1800000000;b=1800000001"), None);
        assert_eq!(embedded_server_time("a1800000000=5+0.1800000000"), None);
    }
}
