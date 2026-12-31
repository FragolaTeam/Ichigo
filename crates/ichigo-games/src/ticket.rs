//! `launch.launcher_ticket`: games that close at start unless their launcher hands them a
//! "ticket", an encrypted record in a shared-memory mapping whose name arrives, also encrypted,
//! on the command line. Everything about a particular game is in this block of its manifest;
//! `ichigo-launcher/src/ticket.rs` does the handing over. The format is documented in
//! game-manifests, `docs/GAME_FORMAT.md`.

use serde_json::{Map, Value};

/// The only `protocol` this launcher knows.
const PROTOCOL: &str = "shared-memory";
/// The only `cipher.algorithm` this launcher knows.
const ALGORITHM: &str = "aes-cbc";

#[derive(Debug, Clone, PartialEq)]
pub struct TicketSpec {
    /// The program to start, relative to the game folder, with `/` separators.
    pub executable: String,
    /// Drive letter that must point at the game folder while the game runs.
    pub drive: Option<char>,
    pub mapping_prefix: String,
    pub mapping_size: u32,
    /// AES-CBC key (16, 24 or 32 bytes) and IV (16 bytes).
    pub key: String,
    pub iv: String,
    /// Arguments that follow the executable; may hold `{...}` placeholders.
    pub args: Vec<String>,
    /// The record written to the mapping; its texts may hold `{...}` placeholders.
    pub payload: Map<String, Value>,
}

/// The ticket declared in the `launch` object of game `id`, if any. A block this launcher
/// cannot understand is ignored with a warning, like any other capability.
pub(crate) fn from_launch(id: &str, launch: Option<&Value>) -> Option<TicketSpec> {
    let block = launch?.get("launcher_ticket")?;
    match parse(block) {
        Ok(spec) => Some(spec),
        Err(error) => {
            tracing::warn!("{id}: launcher_ticket skipped: {error}");
            None
        }
    }
}

fn parse(block: &Value) -> Result<TicketSpec, String> {
    let text = |value: &Value, key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| format!("`{key}` is missing"))
    };

    let protocol = text(block, "protocol")?;
    if protocol != PROTOCOL {
        return Err(format!("unknown `protocol` `{protocol}`"));
    }
    let executable = text(block, "executable")?;
    // It is joined to the game folder: it must stay inside it.
    if executable.contains(['\\', ':'])
        || executable
            .split('/')
            .any(|part| part.is_empty() || part.starts_with('.'))
    {
        return Err(format!(
            "`executable` `{executable}` is not a relative path"
        ));
    }
    let drive = match block.get("drive") {
        None => None,
        Some(value) => {
            let mut letters = value.as_str().unwrap_or_default().chars();
            match (letters.next(), letters.next()) {
                // `c:` is the Windows drive and `z:` the whole file system.
                (Some(letter @ 'd'..='y'), None) => Some(letter),
                _ => return Err("`drive` must be a letter from d to y".into()),
            }
        }
    };
    let mapping_prefix = text(block, "mapping_prefix")?;
    if !mapping_prefix
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err("`mapping_prefix` may only hold letters, digits and `_`".into());
    }
    let mapping_size = block
        .get("mapping_size")
        .and_then(Value::as_u64)
        .filter(|size| (64..=32_768).contains(size))
        .and_then(|size| u32::try_from(size).ok())
        .ok_or("`mapping_size` must be between 64 and 32768")?;
    let cipher = block.get("cipher").ok_or("`cipher` is missing")?;
    let algorithm = text(cipher, "algorithm")?;
    if algorithm != ALGORITHM {
        return Err(format!("unknown `cipher.algorithm` `{algorithm}`"));
    }
    let key = text(cipher, "key")?;
    let iv = text(cipher, "iv")?;
    if ![16, 24, 32].contains(&key.len()) || iv.len() != 16 {
        return Err("`cipher` needs a key of 16, 24 or 32 bytes and an iv of 16".into());
    }
    let args = block
        .get("args")
        .and_then(Value::as_array)
        .ok_or("`args` is missing")?
        .iter()
        .map(|arg| arg.as_str().map(str::to_owned))
        .collect::<Option<Vec<_>>>()
        .ok_or("`args` must be texts")?;
    let payload = block
        .get("payload")
        .and_then(Value::as_object)
        .ok_or("`payload` is missing")?
        .clone();

    Ok(TicketSpec {
        executable,
        drive,
        mapping_prefix,
        mapping_size,
        key,
        iv,
        args,
        payload,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;

    /// The `launch` object of a made-up game: the mechanism knows no particular one.
    fn launch() -> Value {
        serde_json::json!({ "launcher_ticket": {
            "protocol": "shared-memory",
            "executable": "Bin/Game.exe",
            "drive": "g",
            "mapping_prefix": "Game_",
            "mapping_size": 2048,
            "cipher": {"algorithm": "aes-cbc", "key": "0123456789abcdef", "iv": "fedcba9876543210"},
            "args": ["-Key={key}"],
            "payload": {"Id": "{device_id}"}
        }})
    }

    #[test]
    fn a_declared_block_is_read() {
        let spec = from_launch("game", Some(&launch())).unwrap();
        assert_eq!(spec.executable, "Bin/Game.exe");
        assert_eq!(spec.drive, Some('g'));
        assert_eq!(spec.mapping_size, 2048);
        assert_eq!(spec.args, ["-Key={key}"]);
    }

    #[test]
    fn a_game_without_the_block_has_no_ticket() {
        assert!(from_launch("game", None).is_none());
        assert!(from_launch("game", Some(&serde_json::json!({}))).is_none());
    }

    /// Whatever the portal's copies declare must be readable: a skipped block would only show
    /// up as a game that quits by itself.
    #[test]
    fn every_block_of_the_fixtures_is_read() {
        fixtures::install();
        for (id, text) in fixtures::raw().games {
            let manifest: Value = serde_json::from_str(&text.unwrap()).unwrap();
            if let Some(block) = manifest["launch"].get("launcher_ticket") {
                parse(block).unwrap_or_else(|error| panic!("{id}: {error}"));
            }
        }
    }

    #[test]
    fn unknown_and_unsafe_blocks_are_refused() {
        for (key, value) in [
            ("protocol", "pipe"),
            ("executable", "../x.exe"),
            ("executable", "/usr/bin/x"),
            ("executable", "c:/x.exe"),
            ("executable", "a\\x.exe"),
            ("drive", "c"),
            ("drive", "z"),
            ("mapping_prefix", "a b"),
        ] {
            let mut launch = launch();
            launch["launcher_ticket"][key] = value.into();
            assert!(
                from_launch("game", Some(&launch)).is_none(),
                "{key}={value}"
            );
        }
        let mut launch = launch();
        launch["launcher_ticket"]["cipher"]["algorithm"] = "rot13".into();
        assert!(from_launch("game", Some(&launch)).is_none());
    }
}
