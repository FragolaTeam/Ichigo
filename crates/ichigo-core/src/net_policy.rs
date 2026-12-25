//! How the launcher behaves towards a host that limits its clients (GitHub answers `429 Too Many
//! Requests`): which requests can be skipped altogether, and when to stop asking.
//!
//! Nothing here touches a socket (the HTTP code lives in `ichigo-games::http_cache`), so every rule
//! is a pure function or a small value with its clock passed in, and is tested without a network.
//!
//! * [`Validators`] and [`Want`] / [`is_current`]: what is remembered next to a cached file and
//!   whether that is enough to *not* ask the server again.
//! * [`parse_retry_after`] and [`block_duration`]: what a `429` means.
//! * [`Gate`]: a per-host "do not ask before" deadline. The process-wide one ([`blocked_for`],
//!   [`record_limited`], [`record_success`]) is kept on disk, so restarting the launcher does not
//!   start another burst against a host that just said stop.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How long a file whose revision matches the catalog's is trusted without asking again. The
/// revision is the proof of freshness; this bound only limits the damage of a cache that served
/// an older copy of the file than the catalog described (a few minutes of skew after a push).
pub const TRUST_WINDOW: Duration = Duration::from_secs(7 * 24 * 3600);

/// Shortest and longest time a host stays blocked after a `429`, whatever `Retry-After` says: a
/// header of `0` would invite an immediate second burst, a header of days would lock the launcher
/// out of its own games.
const MIN_BLOCK: Duration = Duration::from_secs(5);
const MAX_BLOCK: Duration = Duration::from_secs(3600);
/// First block when the host sends no `Retry-After`; it doubles with every consecutive `429`.
const DEFAULT_BLOCK: Duration = Duration::from_secs(60);

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// Host of an `https://` URL (`github.com` for `https://github.com/a/b?c`), without user info or
/// port. `None` for anything else.
pub fn host_of(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://")?;
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    let host = authority.rsplit('@').next()?.split(':').next()?;
    (!host.is_empty()).then_some(host)
}

/// `url` without its query string and fragment: what may be written to a log (Sophon URLs carry
/// a `password` in the query).
pub fn without_query(url: &str) -> &str {
    &url[..url.find(['?', '#']).unwrap_or(url.len())]
}

// ---------------------------------------------------------------------------------------------
// what is remembered next to a cached file
// ---------------------------------------------------------------------------------------------

/// What the launcher knows about the copy of a file it holds. Stored in `<file>.meta`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Validators {
    /// `ETag` of the response the copy came from, for `If-None-Match`.
    pub etag: Option<String>,
    /// Revision the catalog announced for this copy (see game-manifests' `revisions`).
    pub rev: Option<String>,
    /// Unix time at which the copy was last confirmed to be current (downloaded or `304`).
    pub checked: u64,
}

impl Validators {
    pub fn parse(text: &str) -> Self {
        let mut found = Self::default();
        for line in text.lines() {
            match line.split_once('=') {
                Some(("etag", value)) if !value.is_empty() => found.etag = Some(value.to_owned()),
                Some(("rev", value)) if !value.is_empty() => found.rev = Some(value.to_owned()),
                Some(("checked", value)) => found.checked = value.parse().unwrap_or(0),
                _ => {}
            }
        }
        found
    }

    pub fn render(&self) -> String {
        let mut text = String::new();
        if let Some(etag) = &self.etag {
            text.push_str(&format!("etag={etag}\n"));
        }
        if let Some(rev) = &self.rev {
            text.push_str(&format!("rev={rev}\n"));
        }
        text.push_str(&format!("checked={}\n", self.checked));
        text
    }

    /// What earlier versions of the launcher kept next to an image: only the `ETag`. It has no
    /// check time, so the copy is asked about once and then moves to the format above.
    pub fn from_legacy_etag(text: &str) -> Self {
        Self {
            etag: Some(text.trim().to_owned()).filter(|etag| !etag.is_empty()),
            ..Self::default()
        }
    }
}

/// What a caller needs from a cached copy to use it without asking the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Want<'a> {
    /// The catalog names this revision: the copy is current when it carries the same one.
    Revision(&'a str),
    /// No revision is known: the copy is current for this long after it was last confirmed.
    /// `Duration::ZERO` always asks.
    Within(Duration),
}

/// Whether the copy described by `held` can be used as it is, with no request at all.
pub fn is_current(held: &Validators, want: Want<'_>, now: u64) -> bool {
    // A clock that went backwards must not make an old copy look brand new.
    let Some(age) = now.checked_sub(held.checked) else {
        return false;
    };
    match want {
        // A different revision is stale however recently the file was checked.
        Want::Revision(rev) => held.rev.as_deref() == Some(rev) && age < TRUST_WINDOW.as_secs(),
        Want::Within(ttl) => age < ttl.as_secs(),
    }
}

// ---------------------------------------------------------------------------------------------
// 429
// ---------------------------------------------------------------------------------------------

/// `Retry-After`: a number of seconds or an HTTP date (`Sun, 06 Nov 1994 08:49:37 GMT`), as a
/// wait counted from `now` (unix seconds). `None` when it is neither.
pub fn parse_retry_after(value: &str, now: u64) -> Option<Duration> {
    let value = value.trim();
    if !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()) {
        return value.parse().ok().map(Duration::from_secs);
    }
    http_date(value).map(|at| Duration::from_secs(at.saturating_sub(now)))
}

/// Unix time of an IMF-fixdate (`Sun, 06 Nov 1994 08:49:37 GMT`), the only form HTTP/1.1 still
/// allows servers to send.
fn http_date(value: &str) -> Option<u64> {
    let mut parts = value.split_whitespace();
    let weekday = parts.next()?;
    if !weekday.ends_with(',') {
        return None;
    }
    let day: u64 = parts.next()?.parse().ok()?;
    let month_name = parts.next()?;
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .iter()
    .position(|name| *name == month_name)? as u64
        + 1;
    let year: i64 = parts.next()?.parse().ok()?;
    let mut clock = parts.next()?.split(':');
    let hour: u64 = clock.next()?.parse().ok()?;
    let minute: u64 = clock.next()?.parse().ok()?;
    let second: u64 = clock.next()?.parse().ok()?;
    if parts.next()? != "GMT" || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60
    {
        return None;
    }
    let days = u64::try_from(days_from_civil(year, month, day)).ok()?;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second)
}

/// Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: u64, day: u64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let shifted_month = (month as i64 + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5 + day as i64 - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// How long to stay away after a `429`. The server's own word wins (within sane bounds); without
/// one the wait doubles with every consecutive `429` (`strikes` counts this one).
pub fn block_duration(strikes: u32, retry_after: Option<Duration>) -> Duration {
    match retry_after {
        Some(wait) => wait.clamp(MIN_BLOCK, MAX_BLOCK),
        None => {
            let doublings = strikes.saturating_sub(1).min(16);
            DEFAULT_BLOCK.saturating_mul(1 << doublings).min(MAX_BLOCK)
        }
    }
}

// ---------------------------------------------------------------------------------------------
// the gate
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Block {
    /// Unix time before which the host is not asked.
    until: u64,
    /// Consecutive `429`s, kept after `until` has passed so that the next one waits longer.
    strikes: u32,
}

/// Per-host "do not ask before" deadlines.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Gate {
    blocks: BTreeMap<String, Block>,
}

impl Gate {
    /// `host<TAB>until<TAB>strikes` per line; lines that do not parse are dropped.
    pub fn parse(text: &str) -> Self {
        let mut blocks = BTreeMap::new();
        for line in text.lines() {
            let mut fields = line.split('\t');
            let (Some(host), Some(until), Some(strikes)) =
                (fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            if let (false, Ok(until), Ok(strikes)) =
                (host.is_empty(), until.parse(), strikes.parse())
            {
                blocks.insert(host.to_owned(), Block { until, strikes });
            }
        }
        Self { blocks }
    }

    pub fn render(&self) -> String {
        self.blocks
            .iter()
            .map(|(host, block)| format!("{host}\t{}\t{}\n", block.until, block.strikes))
            .collect()
    }

    /// Time left before `host` may be asked again, if it may not yet.
    pub fn remaining(&self, host: &str, now: u64) -> Option<Duration> {
        let block = self.blocks.get(host)?;
        block
            .until
            .checked_sub(now)
            .filter(|left| *left > 0)
            .map(Duration::from_secs)
    }

    /// Records a `429` from `host`; returns how long it will not be asked.
    pub fn limited(&mut self, host: &str, retry_after: Option<Duration>, now: u64) -> Duration {
        let entry = self.blocks.entry(host.to_owned()).or_insert(Block {
            until: 0,
            strikes: 0,
        });
        entry.strikes = entry.strikes.saturating_add(1);
        let wait = block_duration(entry.strikes, retry_after);
        entry.until = now.saturating_add(wait.as_secs());
        wait
    }

    /// An answer that was not a `429`: the host forgave us. Returns whether anything changed.
    pub fn succeeded(&mut self, host: &str) -> bool {
        self.blocks.remove(host).is_some()
    }
}

// The process-wide gate, loaded from disk on first use. Short lock, never held across I/O: the
// file is written after the lock is released (a stale write by a racing thread costs at most the
// most recent strike, and every strike is rewritten by the next `429` anyway).
static GATE: OnceLock<Mutex<Gate>> = OnceLock::new();

fn gate_path() -> PathBuf {
    crate::settings::data_dir()
        .join("portal")
        .join("rate-limits")
}

fn gate() -> &'static Mutex<Gate> {
    GATE.get_or_init(|| {
        let text = std::fs::read_to_string(gate_path()).unwrap_or_default();
        Mutex::new(Gate::parse(&text))
    })
}

fn persist(text: &str, path: &Path) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let temporary = path.with_extension("part");
    // Best effort: the gate still works in memory when the disk does not.
    if std::fs::write(&temporary, text).is_ok() {
        let _ = std::fs::rename(&temporary, path);
    }
}

/// Time left before `host` may be asked again, if `host` recently answered `429`.
pub fn blocked_for(host: &str) -> Option<Duration> {
    gate()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remaining(host, now())
}

/// Records a `429` from `host`; `retry_after` is the raw `Retry-After` header, if there was one.
/// Returns how long the launcher will now leave the host alone.
pub fn record_limited(host: &str, retry_after: Option<&str>) -> Duration {
    let now = now();
    let retry_after = retry_after.and_then(|value| parse_retry_after(value, now));
    let (wait, text) = {
        let mut gate = gate().lock().unwrap_or_else(PoisonError::into_inner);
        let wait = gate.limited(host, retry_after, now);
        (wait, gate.render())
    };
    persist(&text, &gate_path());
    wait
}

/// Records an answer that was not a `429` (forgets the host's strikes).
pub fn record_success(host: &str) {
    let text = {
        let mut gate = gate().lock().unwrap_or_else(PoisonError::into_inner);
        gate.succeeded(host).then(|| gate.render())
    };
    if let Some(text) = text {
        persist(&text, &gate_path());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_700_000_000;

    fn held(rev: Option<&str>, checked: u64) -> Validators {
        Validators {
            etag: Some("\"abc\"".into()),
            rev: rev.map(str::to_owned),
            checked,
        }
    }

    #[test]
    fn hosts_are_read_from_https_urls_only() {
        assert_eq!(host_of("https://github.com/a/b?c=d"), Some("github.com"));
        assert_eq!(
            host_of("https://user@github.com:8443/x"),
            Some("github.com")
        );
        assert_eq!(host_of("https://example.org"), Some("example.org"));
        assert_eq!(host_of("http://github.com/x"), None);
        assert_eq!(host_of("https:///x"), None);
        assert_eq!(host_of("file:///etc/passwd"), None);
    }

    #[test]
    fn a_query_string_never_reaches_a_log() {
        assert_eq!(
            without_query("https://api/getBuild?password=secret&x=1"),
            "https://api/getBuild"
        );
        assert_eq!(without_query("https://a/b#frag"), "https://a/b");
        assert_eq!(without_query("https://a/b"), "https://a/b");
    }

    #[test]
    fn validators_survive_a_round_trip_and_ignore_what_they_do_not_know() {
        let value = held(Some("0123456789abcdef"), 42);
        assert_eq!(Validators::parse(&value.render()), value);
        let bare = Validators {
            etag: None,
            rev: None,
            checked: 7,
        };
        assert_eq!(Validators::parse(&bare.render()), bare);
        assert_eq!(
            Validators::parse("future=1\nchecked=9\nrev=\netag=W/\"x\"\ngarbage"),
            Validators {
                etag: Some("W/\"x\"".into()),
                rev: None,
                checked: 9
            }
        );
        assert_eq!(Validators::parse("checked=not a number").checked, 0);
        assert_eq!(Validators::parse(""), Validators::default());
    }

    #[test]
    fn the_legacy_etag_file_becomes_validators_that_must_be_asked_about_once() {
        let legacy = Validators::from_legacy_etag("\"v1\"\n");
        assert_eq!(legacy.etag.as_deref(), Some("\"v1\""));
        assert_eq!(legacy.checked, 0);
        assert!(!is_current(
            &legacy,
            Want::Within(Duration::from_secs(3600)),
            NOW
        ));
        assert_eq!(Validators::from_legacy_etag("  \n").etag, None);
    }

    #[test]
    fn a_matching_revision_means_no_request_and_a_different_one_always_means_one() {
        let value = held(Some("aaaa"), NOW - 60);
        assert!(is_current(&value, Want::Revision("aaaa"), NOW));
        // Checked a minute ago, but the catalog now names another revision.
        assert!(!is_current(&value, Want::Revision("bbbb"), NOW));
        // A copy kept without any revision cannot vouch for one.
        assert!(!is_current(&held(None, NOW), Want::Revision("aaaa"), NOW));
    }

    #[test]
    fn a_revision_is_trusted_for_the_trust_window_and_then_asked_about_again() {
        let window = TRUST_WINDOW.as_secs();
        let value = |age: u64| held(Some("aaaa"), NOW - age);
        assert!(is_current(&value(window - 1), Want::Revision("aaaa"), NOW));
        assert!(!is_current(&value(window), Want::Revision("aaaa"), NOW));
    }

    #[test]
    fn without_a_revision_the_time_to_live_decides() {
        let ttl = Duration::from_secs(3600);
        assert!(is_current(&held(None, NOW - 3599), Want::Within(ttl), NOW));
        assert!(!is_current(&held(None, NOW - 3600), Want::Within(ttl), NOW));
        // A revision on the copy does not matter when the caller has none to compare.
        assert!(is_current(
            &held(Some("x"), NOW - 10),
            Want::Within(ttl),
            NOW
        ));
        // Zero always asks.
        assert!(!is_current(
            &held(None, NOW),
            Want::Within(Duration::ZERO),
            NOW
        ));
    }

    #[test]
    fn a_clock_that_went_backwards_never_makes_a_copy_current() {
        let future = held(Some("aaaa"), NOW + 100);
        assert!(!is_current(&future, Want::Revision("aaaa"), NOW));
        assert!(!is_current(
            &future,
            Want::Within(Duration::from_secs(10)),
            NOW
        ));
    }

    #[test]
    fn retry_after_as_seconds() {
        assert_eq!(
            parse_retry_after("120", NOW),
            Some(Duration::from_secs(120))
        );
        assert_eq!(parse_retry_after(" 7 ", NOW), Some(Duration::from_secs(7)));
        assert_eq!(parse_retry_after("0", NOW), Some(Duration::ZERO));
        assert_eq!(parse_retry_after("-5", NOW), None);
        assert_eq!(parse_retry_after("1.5", NOW), None);
        assert_eq!(parse_retry_after("", NOW), None);
        assert_eq!(parse_retry_after("soon", NOW), None);
    }

    #[test]
    fn retry_after_as_an_http_date() {
        // 1994-11-06 08:49:37 GMT is 784111777 (the example of RFC 9110).
        let at = 784_111_777;
        assert_eq!(
            parse_retry_after("Sun, 06 Nov 1994 08:49:37 GMT", at - 90),
            Some(Duration::from_secs(90))
        );
        // A date in the past means "now".
        assert_eq!(
            parse_retry_after("Sun, 06 Nov 1994 08:49:37 GMT", at + 5),
            Some(Duration::ZERO)
        );
        assert_eq!(parse_retry_after("Sun, 06 Nov 1994 08:49:37 PST", at), None);
        assert_eq!(parse_retry_after("Sun, 32 Nov 1994 08:49:37 GMT", at), None);
        assert_eq!(parse_retry_after("Sun, 06 Foo 1994 08:49:37 GMT", at), None);
        assert_eq!(parse_retry_after("06 Nov 1994 08:49:37 GMT", at), None);
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
    }

    #[test]
    fn the_servers_word_wins_within_bounds_and_silence_backs_off_exponentially() {
        let secs = Duration::from_secs;
        assert_eq!(block_duration(1, Some(secs(30))), secs(30));
        // The word of the server wins over the strikes.
        assert_eq!(block_duration(9, Some(secs(30))), secs(30));
        assert_eq!(block_duration(1, Some(Duration::ZERO)), MIN_BLOCK);
        assert_eq!(block_duration(1, Some(secs(86_400))), MAX_BLOCK);
        assert_eq!(block_duration(1, None), secs(60));
        assert_eq!(block_duration(2, None), secs(120));
        assert_eq!(block_duration(3, None), secs(240));
        assert_eq!(block_duration(40, None), MAX_BLOCK);
        assert_eq!(block_duration(0, None), secs(60));
    }

    #[test]
    fn a_blocked_host_is_left_alone_until_the_deadline() {
        let mut gate = Gate::default();
        assert_eq!(gate.remaining("github.com", NOW), None);
        let wait = gate.limited("github.com", Some(Duration::from_secs(90)), NOW);
        assert_eq!(wait, Duration::from_secs(90));
        assert_eq!(
            gate.remaining("github.com", NOW),
            Some(Duration::from_secs(90))
        );
        assert_eq!(
            gate.remaining("github.com", NOW + 89),
            Some(Duration::from_secs(1))
        );
        assert_eq!(gate.remaining("github.com", NOW + 90), None);
        // Another host is not affected.
        assert_eq!(gate.remaining("example.org", NOW), None);
    }

    #[test]
    fn consecutive_429s_without_a_retry_after_wait_longer_and_success_forgives() {
        let mut gate = Gate::default();
        assert_eq!(gate.limited("h", None, NOW), Duration::from_secs(60));
        // The block has passed, the strike has not been forgiven.
        assert_eq!(gate.limited("h", None, NOW + 61), Duration::from_secs(120));
        assert!(gate.succeeded("h"));
        assert!(!gate.succeeded("h"));
        assert_eq!(gate.limited("h", None, NOW + 500), Duration::from_secs(60));
    }

    #[test]
    fn the_gate_survives_a_restart_and_ignores_damaged_lines() {
        let mut gate = Gate::default();
        gate.limited("github.com", Some(Duration::from_secs(300)), NOW);
        gate.limited("other.example", None, NOW);
        assert_eq!(Gate::parse(&gate.render()), gate);
        let damaged = "github.com\t1700000300\t1\nno tabs here\n\t5\t1\nx\tnot-a-number\t1\nh\t1\n";
        let parsed = Gate::parse(damaged);
        assert_eq!(
            parsed.remaining("github.com", NOW),
            Some(Duration::from_secs(300))
        );
        assert_eq!(parsed.render(), "github.com\t1700000300\t1\n");
    }
}
