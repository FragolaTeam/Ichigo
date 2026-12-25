//! The only way the launcher fetches files of the game portal and of the download manifests
//! from the web. One request is the exception, not the rule:
//!
//! 1. A cached copy that is still current (same catalog revision, or confirmed recently) is used
//!    with **no request** (`ichigo_core::net_policy::is_current`).
//! 2. Otherwise the server is asked, with `If-None-Match` when the `ETag` is known: a `304` keeps
//!    the copy and only renews its check time.
//! 3. A `429` (and a `503` that carries `Retry-After`) is never retried: the host is put behind
//!    the persistent gate for as long as it asked, and every caller keeps its cached copy.
//! 4. Requests run one at a time (`TURN`). A second caller for the same file waits, then finds it
//!    current instead of asking again.
//!
//! A body is validated *before* it replaces the cached copy, so a broken file never removes a
//! working one. Nothing here is GTK.

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use ichigo_core::net_policy::{self, Validators, Want};

/// An image that failed is not asked for again for this long. Widgets redraw and ask again; the
/// portal's own refresh is explicit and sparse, so only images are covered.
const COOL_DOWN: Duration = Duration::from_secs(15);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);

/// What the body must look like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    /// Not empty and an image: `Content-Type: image/*`, or, when the host labels it otherwise
    /// (some raw file hosts serve `.avif` as `application/octet-stream`), a body whose first
    /// bytes are those of a known picture format. An error page served with a 200 never becomes
    /// a picture.
    Image,
}

/// Checks a body before it is stored; `Err` carries the reason it was refused.
pub type Validate<'a> = dyn Fn(&[u8]) -> Result<(), String> + 'a;

/// Everything one fetch needs. `validate` sees the body before it is stored.
pub struct Spec<'a> {
    pub url: &'a str,
    /// Where the copy is kept; its validators live in `<path>.meta`.
    pub path: &'a Path,
    pub want: Want<'a>,
    pub kind: Kind,
    pub max_bytes: u64,
    pub timeout: Duration,
    pub validate: Option<&'a Validate<'a>>,
}

/// How a successful fetch got its file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// The copy was current: no request.
    Current,
    /// The server confirmed the copy (`304`).
    NotModified,
    /// A new or changed file was written.
    Downloaded,
    /// The network could not be used (the text says why); the existing copy stands.
    Kept(String),
}

impl Source {
    pub fn changed(&self) -> bool {
        matches!(self, Source::Downloaded)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    /// The host asked to be left alone; there is no copy to fall back on.
    RateLimited(Duration),
    Failed(String),
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FetchError::RateLimited(wait) => {
                write!(f, "rate limited, not asking again for {}s", wait.as_secs())
            }
            FetchError::Failed(text) => f.write_str(text),
        }
    }
}

impl std::error::Error for FetchError {}

/// Whether `url` may be fetched at all: portal files and the images they reference live on the
/// web over TLS, never on a local or plain-text address.
pub fn is_https(url: &str) -> bool {
    url.starts_with("https://")
}

// Single flight: held across the request on purpose, so concurrent callers wait for one result
// instead of repeating it (see "Two kinds of lock" in ARCHITECTURE.md).
static TURN: Mutex<()> = Mutex::new(());

// Images that failed recently. Short lock, never held across I/O.
static FAILED: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);

fn client() -> Result<&'static reqwest::blocking::Client, String> {
    static CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();
    if let Some(client) = CLIENT.get() {
        return Ok(client);
    }
    let built = reqwest::blocking::Client::builder()
        .user_agent(ichigo_core::http::user_agent())
        .connect_timeout(CONNECT_TIMEOUT)
        .build()
        .map_err(|error| format!("creating the HTTP client: {error}"))?;
    Ok(CLIENT.get_or_init(|| built))
}

fn recently_failed(url: &str) -> bool {
    FAILED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .and_then(|map| map.get(url))
        .is_some_and(|at| at.elapsed() < COOL_DOWN)
}

fn note_failure(url: &str, failed: bool) {
    let mut guard = FAILED.lock().unwrap_or_else(PoisonError::into_inner);
    let map = guard.get_or_insert_with(HashMap::new);
    if failed {
        map.insert(url.to_owned(), Instant::now());
    } else {
        map.remove(url);
    }
}

fn meta_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".meta");
    PathBuf::from(name)
}

fn legacy_etag_path(path: &Path) -> PathBuf {
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("img");
    path.with_extension(format!("{extension}.etag"))
}

fn read_validators(path: &Path) -> Option<Validators> {
    if !path.is_file() {
        return None;
    }
    if let Ok(text) = fs::read_to_string(meta_path(path)) {
        return Some(Validators::parse(&text));
    }
    // A copy from before this module: it still knows its ETag (images) or nothing (portal files).
    Some(
        fs::read_to_string(legacy_etag_path(path))
            .map(|text| Validators::from_legacy_etag(&text))
            .unwrap_or_default(),
    )
}

/// Writes through a temporary file, so a crash never leaves half a file behind.
fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut name = path.as_os_str().to_owned();
    name.push(".part");
    let temporary = PathBuf::from(name);
    fs::write(&temporary, bytes)?;
    fs::rename(&temporary, path)
}

fn store_validators(path: &Path, validators: &Validators) {
    let _ = write_atomic(&meta_path(path), validators.render().as_bytes());
    let _ = fs::remove_file(legacy_etag_path(path));
}

/// Removes a cached file with everything stored next to it.
pub fn remove(path: &Path) {
    let _ = fs::remove_file(path);
    let _ = fs::remove_file(meta_path(path));
    let _ = fs::remove_file(legacy_etag_path(path));
}

/// The revision to remember with a copy that was just confirmed.
fn revision_of(want: Want<'_>) -> Option<String> {
    match want {
        Want::Revision(rev) => Some(rev.to_owned()),
        Want::Within(_) => None,
    }
}

/// Makes sure the copy at `spec.path` is current, asking the server only when it has to; blocking.
/// `Ok` also covers "the network failed but there is a copy" ([`Source::Kept`]).
pub fn fetch(spec: &Spec) -> Result<Source, FetchError> {
    fetch_with(spec, &Gate::PROCESS)
}

/// What a fetch asks of, and tells, the per-host gate. The process-wide gate lives on disk, so
/// tests pass their own.
struct Gate<'a> {
    blocked_for: &'a dyn Fn(&str) -> Option<Duration>,
    limited: &'a dyn Fn(&str, Option<&str>) -> Duration,
    succeeded: &'a dyn Fn(&str),
}

impl Gate<'static> {
    const PROCESS: Gate<'static> = Gate {
        blocked_for: &net_policy::blocked_for,
        limited: &net_policy::record_limited,
        succeeded: &net_policy::record_success,
    };
}

/// Only TLS addresses are fetched; the tests of this module talk to a server on this machine.
fn allowed(url: &str) -> bool {
    is_https(url) || (cfg!(test) && url.starts_with("http://127.0.0.1:"))
}

fn fetch_with(spec: &Spec, gate: &Gate) -> Result<Source, FetchError> {
    if !allowed(spec.url) {
        return Err(FetchError::Failed(format!(
            "{}: only https addresses are fetched",
            net_policy::without_query(spec.url)
        )));
    }
    let current = |held: &Option<Validators>| {
        held.as_ref()
            .is_some_and(|held| net_policy::is_current(held, spec.want, net_policy::now()))
    };
    let held = read_validators(spec.path);
    if current(&held) {
        return Ok(Source::Current);
    }
    let host = net_policy::host_of(spec.url).unwrap_or_default();
    let kept = |error: FetchError| match &held {
        Some(_) => Ok(Source::Kept(error.to_string())),
        None => Err(error),
    };
    // Cheap refusals first, without waiting for the turn.
    if let Some(wait) = (gate.blocked_for)(host) {
        return kept(FetchError::RateLimited(wait));
    }
    if spec.kind == Kind::Image && recently_failed(spec.url) {
        return kept(FetchError::Failed(format!(
            "{}: failed a moment ago, not asking again yet",
            spec.url
        )));
    }

    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    // Whoever held the turn may have fetched this very file, or been told to stop.
    let held = read_validators(spec.path);
    if current(&held) {
        return Ok(Source::Current);
    }
    if let Some(wait) = (gate.blocked_for)(host) {
        return kept(FetchError::RateLimited(wait));
    }
    match request(spec, host, held.as_ref(), gate) {
        Ok(source) => {
            note_failure(spec.url, false);
            Ok(source)
        }
        Err(error) => {
            if matches!(error, FetchError::Failed(_)) {
                note_failure(spec.url, true);
            }
            kept(error)
        }
    }
}

/// Whether `bytes` start like a picture the launcher shows: PNG, JPEG, GIF, WebP, AVIF or SVG.
/// Used only when the server's `Content-Type` does not say `image/*`.
fn sniffs_as_image(bytes: &[u8]) -> bool {
    let riff_webp = bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP";
    let avif =
        bytes.len() >= 12 && &bytes[4..8] == b"ftyp" && matches!(&bytes[8..12], b"avif" | b"avis");
    let svg = {
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(512)]);
        let head = head.trim_start_matches('\u{feff}').trim_start();
        head.starts_with("<svg") || (head.starts_with("<?xml") && head.contains("<svg"))
    };
    riff_webp
        || avif
        || svg
        || bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(&[0xff, 0xd8, 0xff])
        || bytes.starts_with(b"GIF8")
}

fn request(
    spec: &Spec,
    host: &str,
    held: Option<&Validators>,
    gate: &Gate,
) -> Result<Source, FetchError> {
    let failed = |error: String| FetchError::Failed(format!("{}: {error}", spec.url));
    let mut builder = client().map_err(FetchError::Failed)?.get(spec.url);
    builder = builder.timeout(spec.timeout);
    let sent_etag = held.and_then(|held| held.etag.as_deref());
    if let Some(etag) = sent_etag {
        builder = builder.header(reqwest::header::IF_NONE_MATCH, etag);
    }
    let response = builder.send().map_err(|error| failed(error.to_string()))?;
    let status = response.status();
    let retry_after = response
        .headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);

    if status == reqwest::StatusCode::TOO_MANY_REQUESTS
        || (status == reqwest::StatusCode::SERVICE_UNAVAILABLE && retry_after.is_some())
    {
        let wait = (gate.limited)(host, retry_after.as_deref());
        tracing::warn!(
            "[portal-http] {host} answered {status}; not asking again for {}s",
            wait.as_secs()
        );
        return Err(FetchError::RateLimited(wait));
    }
    (gate.succeeded)(host);

    if status == reqwest::StatusCode::NOT_MODIFIED && sent_etag.is_some() {
        let mut validators = held.cloned().unwrap_or_default();
        validators.checked = net_policy::now();
        validators.rev = revision_of(spec.want).or(validators.rev);
        store_validators(spec.path, &validators);
        return Ok(Source::NotModified);
    }
    if !status.is_success() {
        return Err(failed(format!("HTTP {status}")));
    }
    let declared_image = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    if response
        .content_length()
        .is_some_and(|len| len > spec.max_bytes)
    {
        return Err(failed(format!("larger than {} bytes", spec.max_bytes)));
    }
    let etag = response
        .headers()
        .get(reqwest::header::ETAG)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let bytes = response
        .bytes()
        .map_err(|error| failed(error.to_string()))?;
    if bytes.is_empty() || bytes.len() as u64 > spec.max_bytes {
        return Err(failed(format!("unusable size {}", bytes.len())));
    }
    if spec.kind == Kind::Image {
        let labelled = declared_image
            .as_deref()
            .is_some_and(|kind| kind.starts_with("image/"));
        if !labelled && !sniffs_as_image(&bytes) {
            return Err(failed(format!(
                "not an image (Content-Type: {})",
                declared_image.as_deref().unwrap_or("none")
            )));
        }
    }
    if let Some(validate) = spec.validate {
        validate(&bytes).map_err(|reason| failed(format!("did not validate: {reason}")))?;
    }
    write_atomic(spec.path, &bytes).map_err(|error| failed(error.to_string()))?;
    store_validators(
        spec.path,
        &Validators {
            etag,
            rev: revision_of(spec.want),
            checked: net_policy::now(),
        },
    );
    Ok(Source::Downloaded)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ichigo-http-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("the temporary directory can be created");
        dir
    }

    fn spec<'a>(url: &'a str, path: &'a Path, want: Want<'a>) -> Spec<'a> {
        Spec {
            url,
            path,
            want,
            kind: Kind::Text,
            max_bytes: 1024,
            timeout: Duration::from_secs(1),
            validate: None,
        }
    }

    /// A gate that never blocks and remembers nothing.
    fn quiet() -> Gate<'static> {
        Gate {
            blocked_for: &|_| None,
            limited: &|_, _| Duration::ZERO,
            succeeded: &|_| {},
        }
    }

    type Seen = std::sync::Arc<Mutex<Vec<String>>>;

    /// A server on this machine that answers the given raw responses, one per connection, in
    /// order, and records the head of every request it receives.
    fn serve(responses: Vec<String>) -> (String, Seen) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let base = format!(
            "http://127.0.0.1:{}",
            listener.local_addr().expect("addr").port()
        );
        let seen: Seen = Seen::default();
        let log = seen.clone();
        std::thread::spawn(move || {
            for response in responses {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let mut head = Vec::new();
                let mut byte = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n == 1) {
                    head.push(byte[0]);
                }
                log.lock()
                    .expect("log")
                    .push(String::from_utf8_lossy(&head).to_lowercase());
                let _ = stream.write_all(response.as_bytes());
            }
        });
        (base, seen)
    }

    fn reply(status: &str, headers: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    fn requests(seen: &Seen) -> usize {
        seen.lock().expect("log").len()
    }

    #[test]
    fn download_then_no_request_while_the_revision_matches_then_one_conditional_request() {
        let dir = scratch("flow");
        let path = dir.join("a.json");
        let (base, seen) = serve(vec![
            reply("200 OK", "ETag: \"e1\"\r\n", "{\"a\":1}"),
            reply("304 Not Modified", "", ""),
        ]);
        let url = format!("{base}/a.json");
        let first = fetch_with(&spec(&url, &path, Want::Revision("r1")), &quiet());
        assert_eq!(first, Ok(Source::Downloaded));
        assert_eq!(fs::read_to_string(&path).expect("read"), "{\"a\":1}");
        // Same revision: no request, not even a conditional one.
        let again = fetch_with(&spec(&url, &path, Want::Revision("r1")), &quiet());
        assert_eq!(again, Ok(Source::Current));
        assert_eq!(requests(&seen), 1);
        // The catalog now names another revision: one request, conditional on the ETag.
        let changed = fetch_with(&spec(&url, &path, Want::Revision("r2")), &quiet());
        assert_eq!(changed, Ok(Source::NotModified));
        assert_eq!(requests(&seen), 2);
        assert!(seen.lock().expect("log")[1].contains("if-none-match: \"e1\""));
        // The 304 recorded the new revision: current again, still no third request.
        let settled = fetch_with(&spec(&url, &path, Want::Revision("r2")), &quiet());
        assert_eq!(settled, Ok(Source::Current));
        assert_eq!(requests(&seen), 2);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_429_is_never_retried_is_reported_to_the_gate_and_the_copy_stands() {
        let dir = scratch("limited");
        let path = dir.join("a.json");
        fs::write(&path, "{\"old\":true}").expect("write");
        let (base, seen) = serve(vec![
            reply("429 Too Many Requests", "Retry-After: 120\r\n", "slow down"),
            reply("200 OK", "", "{}"),
        ]);
        let told: Mutex<Vec<(String, Option<String>)>> = Mutex::new(Vec::new());
        let limited = |host: &str, after: Option<&str>| {
            told.lock()
                .expect("told")
                .push((host.to_owned(), after.map(str::to_owned)));
            Duration::from_secs(120)
        };
        let gate = Gate {
            limited: &limited,
            ..quiet()
        };
        let url = format!("{base}/a.json");
        let result = fetch_with(&spec(&url, &path, Want::Within(Duration::ZERO)), &gate);
        assert!(
            matches!(&result, Ok(Source::Kept(reason)) if reason.contains("120s")),
            "{result:?}"
        );
        assert_eq!(fs::read_to_string(&path).expect("read"), "{\"old\":true}");
        // Exactly one request: the second scripted response was never asked for.
        assert_eq!(requests(&seen), 1);
        assert_eq!(told.lock().expect("told")[0].1.as_deref(), Some("120"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_429_without_a_copy_is_an_error_that_says_how_long_to_wait() {
        let dir = scratch("limited-bare");
        let path = dir.join("a.json");
        let (base, _) = serve(vec![reply("429 Too Many Requests", "", "")]);
        let gate = Gate {
            limited: &|_, _| Duration::from_secs(60),
            ..quiet()
        };
        let url = format!("{base}/a.json");
        assert_eq!(
            fetch_with(&spec(&url, &path, Want::Within(Duration::ZERO)), &gate),
            Err(FetchError::RateLimited(Duration::from_secs(60)))
        );
        assert!(!path.exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_body_that_does_not_validate_never_replaces_the_copy() {
        let dir = scratch("invalid");
        let path = dir.join("a.json");
        fs::write(&path, "{\"good\":true}").expect("write");
        let (base, _) = serve(vec![reply("200 OK", "", "<html>oops</html>")]);
        let is_json = |bytes: &[u8]| {
            serde_json::from_slice::<serde_json::Value>(bytes)
                .map(|_| ())
                .map_err(|error| error.to_string())
        };
        let url = format!("{base}/a.json");
        let mut checked = spec(&url, &path, Want::Within(Duration::ZERO));
        checked.validate = Some(&is_json);
        let result = fetch_with(&checked, &quiet());
        assert!(
            matches!(&result, Ok(Source::Kept(reason)) if reason.contains("did not validate")),
            "{result:?}"
        );
        assert_eq!(fs::read_to_string(&path).expect("read"), "{\"good\":true}");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn an_error_page_is_not_a_picture_and_a_failed_picture_is_not_asked_for_again_at_once() {
        let dir = scratch("image");
        let path = dir.join("logo.avif");
        let (base, seen) = serve(vec![
            reply("200 OK", "Content-Type: text/html\r\n", "<html></html>"),
            reply("200 OK", "Content-Type: image/avif\r\n", "AVIF"),
        ]);
        let url = format!("{base}/logo.avif");
        let mut image = spec(&url, &path, Want::Within(Duration::from_secs(60)));
        image.kind = Kind::Image;
        assert!(fetch_with(&image, &quiet()).is_err());
        assert!(!path.exists());
        // A widget redrawing right away does not cost another request.
        assert!(fetch_with(&image, &quiet()).is_err());
        assert_eq!(requests(&seen), 1);
        note_failure(&url, false);
        assert_eq!(fetch_with(&image, &quiet()), Ok(Source::Downloaded));
        assert_eq!(fs::read(&path).expect("read"), b"AVIF");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_picture_the_host_labels_as_octet_stream_is_kept_when_its_bytes_are_an_image() {
        // Some raw file hosts serve `.avif` as application/octet-stream.
        let dir = scratch("octet");
        let path = dir.join("logo.avif");
        let avif = "\0\0\0\x1cftypavif\0\0\0\0avifmif1";
        let (base, _) = serve(vec![reply(
            "200 OK",
            "Content-Type: application/octet-stream\r\n",
            avif,
        )]);
        let url = format!("{base}/logo.avif");
        let mut image = spec(&url, &path, Want::Within(Duration::from_secs(60)));
        image.kind = Kind::Image;
        assert_eq!(fetch_with(&image, &quiet()), Ok(Source::Downloaded));
        assert_eq!(fs::read(&path).expect("read"), avif.as_bytes());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn an_unlabelled_error_page_is_still_not_a_picture() {
        let dir = scratch("octet-html");
        let path = dir.join("logo.avif");
        let (base, _) = serve(vec![reply(
            "200 OK",
            "Content-Type: application/octet-stream\r\n",
            "<html>sign in</html>",
        )]);
        let url = format!("{base}/logo.avif");
        let mut image = spec(&url, &path, Want::Within(Duration::from_secs(60)));
        image.kind = Kind::Image;
        let result = fetch_with(&image, &quiet());
        assert!(
            matches!(&result, Err(FetchError::Failed(reason)) if reason.contains("not an image")),
            "{result:?}"
        );
        assert!(!path.exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn callers_asking_for_the_same_file_at_once_cost_one_request() {
        let dir = scratch("single-flight");
        let path = dir.join("a.json");
        let (base, seen) = serve(vec![
            reply("200 OK", "ETag: \"e\"\r\n", "{}"),
            reply("200 OK", "", "{\"second\":true}"),
        ]);
        let url = format!("{base}/a.json");
        let outcomes: Vec<_> = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..4)
                .map(|_| {
                    scope.spawn(|| {
                        fetch_with(
                            &spec(&url, &path, Want::Within(Duration::from_secs(60))),
                            &quiet(),
                        )
                    })
                })
                .collect();
            workers
                .into_iter()
                .map(|w| w.join().expect("worker"))
                .collect()
        });
        assert!(outcomes.iter().all(Result::is_ok), "{outcomes:?}");
        assert_eq!(
            outcomes
                .iter()
                .filter(|o| **o == Ok(Source::Downloaded))
                .count(),
            1
        );
        assert_eq!(requests(&seen), 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn only_https_is_fetched_and_nothing_touches_the_network_for_it() {
        let dir = scratch("scheme");
        let path = dir.join("a.json");
        let spec = spec(
            "http://example.invalid/a.json",
            &path,
            Want::Within(Duration::ZERO),
        );
        assert!(matches!(fetch(&spec), Err(FetchError::Failed(_))));
        assert!(is_https("https://github.com/x"));
        assert!(!is_https("file:///etc/passwd"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_current_copy_is_served_without_any_request() {
        let dir = scratch("current");
        let path = dir.join("a.json");
        fs::write(&path, "{}").expect("write");
        let validators = Validators {
            etag: None,
            rev: Some("r1".into()),
            checked: net_policy::now(),
        };
        store_validators(&path, &validators);
        // `.invalid` never resolves: reaching the network would be an error.
        let url = "https://example.invalid/a.json";
        assert_eq!(
            fetch(&spec(url, &path, Want::Revision("r1"))),
            Ok(Source::Current)
        );
        assert_eq!(
            fetch(&spec(url, &path, Want::Within(Duration::from_secs(60)))),
            Ok(Source::Current)
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn when_the_network_fails_the_copy_stands_and_without_one_it_is_an_error() {
        let dir = scratch("offline");
        let path = dir.join("a.json");
        let url = "https://example.invalid/a.json";
        // No copy: the failure is the answer.
        assert!(fetch_with(&spec(url, &path, Want::Within(Duration::ZERO)), &quiet()).is_err());
        // A copy whose revision is outdated: still served, with the reason.
        fs::write(&path, "{}").expect("write");
        store_validators(
            &path,
            &Validators {
                etag: Some("\"x\"".into()),
                rev: Some("old".into()),
                checked: net_policy::now(),
            },
        );
        assert!(matches!(
            fetch_with(&spec(url, &path, Want::Revision("new")), &quiet()),
            Ok(Source::Kept(_))
        ));
        assert_eq!(fs::read_to_string(&path).expect("read"), "{}");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_blocked_host_is_not_contacted_and_the_copy_stands() {
        let dir = scratch("blocked");
        let path = dir.join("a.json");
        let url = "https://example.invalid/a.json";
        let blocked = Gate {
            blocked_for: &|_| Some(Duration::from_secs(30)),
            ..quiet()
        };
        let want = Want::Within(Duration::ZERO);
        // No copy: the caller learns how long to wait, without a request being made.
        assert_eq!(
            fetch_with(&spec(url, &path, want), &blocked),
            Err(FetchError::RateLimited(Duration::from_secs(30)))
        );
        fs::write(&path, "{}").expect("write");
        assert!(matches!(
            fetch_with(&spec(url, &path, want), &blocked),
            Ok(Source::Kept(reason)) if reason.contains("30s")
        ));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn validators_live_next_to_the_file_and_the_legacy_etag_is_migrated() {
        let dir = scratch("meta");
        let path = dir.join("abc-logo.avif");
        assert_eq!(read_validators(&path), None, "no file, no validators");
        fs::write(&path, "x").expect("write");
        fs::write(legacy_etag_path(&path), "\"old\"\n").expect("write");
        let legacy = read_validators(&path).expect("the file exists");
        assert_eq!(legacy.etag.as_deref(), Some("\"old\""));
        assert_eq!(legacy.checked, 0);
        let renewed = Validators {
            checked: 5,
            ..legacy
        };
        store_validators(&path, &renewed);
        assert!(!legacy_etag_path(&path).exists());
        assert_eq!(read_validators(&path), Some(renewed));
        remove(&path);
        assert!(!path.exists() && !meta_path(&path).exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_file_without_any_sidecar_is_known_but_never_current() {
        let dir = scratch("bare");
        let path = dir.join("catalog.json");
        fs::write(&path, "{}").expect("write");
        let held = read_validators(&path).expect("the file exists");
        assert_eq!(held, Validators::default());
        assert!(!net_policy::is_current(
            &held,
            Want::Within(Duration::from_secs(3600)),
            net_policy::now()
        ));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_failed_image_is_remembered_for_a_moment_only() {
        let url = "https://example.invalid/remembered.avif";
        assert!(!recently_failed(url));
        note_failure(url, true);
        assert!(recently_failed(url));
        note_failure(url, false);
        assert!(!recently_failed(url));
    }
}
