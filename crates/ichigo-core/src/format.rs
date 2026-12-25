//! Pure text formatting of sizes and durations, kept out of the GTK crates so it can be tested
//! without a display.
//!
//! The launcher shows sizes and durations in several styles on purpose; each one has its own
//! function and its own test, so that none of them changes by accident when another is edited.
//! Other styles live next to their domain: `ichigo_downloads::format_bytes` (binary units, always
//! with a decimal) and the launch report's own duration format in `ichigo-launcher`.

use std::time::Duration;

/// Disk size as shown in game settings: `"512 B"`, `"1.5 KB"`, `"2.0 GB"`.
///
/// Units are labelled KB/MB/GB but computed in powers of 1024, and anything of a terabyte or more
/// stays in GB. Plain bytes carry no decimal.
pub fn size_label(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Elapsed time as shown in the download details window: `mm:ss`, or `h:mm:ss` from one hour on.
pub fn clock_duration(duration: Duration) -> String {
    let seconds = duration.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_label_truth_table() {
        let cases: [(u64, &str); 9] = [
            (0, "0 B"),
            (1023, "1023 B"),
            (1024, "1.0 KB"),
            (1536, "1.5 KB"),
            (1024 * 1024, "1.0 MB"),
            (5 * 1024 * 1024 * 1024 / 2, "2.5 GB"),
            (1024u64.pow(3), "1.0 GB"),
            (1024u64.pow(4), "1024.0 GB"),
            (u64::MAX, "17179869184.0 GB"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(size_label(bytes), expected, "{bytes} bytes");
        }
    }

    #[test]
    fn clock_duration_truth_table() {
        let cases: [(u64, &str); 7] = [
            (0, "00:00"),
            (9, "00:09"),
            (61, "01:01"),
            (3599, "59:59"),
            (3600, "1:00:00"),
            (3661, "1:01:01"),
            (36000, "10:00:00"),
        ];
        for (seconds, expected) in cases {
            assert_eq!(
                clock_duration(Duration::from_secs(seconds)),
                expected,
                "{seconds}s"
            );
        }
    }

    #[test]
    fn clock_duration_drops_sub_second_parts() {
        assert_eq!(clock_duration(Duration::from_millis(59_999)), "00:59");
    }
}
