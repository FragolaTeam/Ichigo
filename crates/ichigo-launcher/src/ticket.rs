//! Hands a game the ticket it expects from its launcher (`launch.launcher_ticket`, see
//! `ichigo_games::ticket`). Without it such a game quits by itself, with exit code 0, as soon
//! as its first logo is up.
//!
//! The ticket is an encrypted record in a shared-memory mapping, which only a Windows program
//! can create, so Proton starts the program built from `helper/ticket.c` and that one starts the
//! game. The short drive some games need is a link in the prefix, made here.

use std::path::{Path, PathBuf};

use aes::cipher::{block_padding::Pkcs7, BlockEncryptMut, KeyIvInit};
use anyhow::{anyhow, bail, Context, Result};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use serde_json::Value;

use ichigo_games::catalog::GameCatalogEntry;
use ichigo_games::ticket::TicketSpec;

/// Built from `helper/ticket.c` by `helper/build.sh`.
const HELPER: &[u8] = include_bytes!("../helper/ichigo-ticket.exe");

/// Variable that carries the encrypted record; the launch report shows only its size.
pub(super) const PAYLOAD_VARIABLE: &str = "ICHIGO_TICKET_PAYLOAD";

/// What the launch needs to go through the helper.
pub(super) struct Ticket {
    /// The helper, which takes the place of the game executable in the Proton command.
    pub(super) helper: PathBuf,
    /// The helper's arguments: the game, then what the ticket adds.
    pub(super) args: Vec<String>,
    pub(super) env: Vec<(String, String)>,
}

/// The moment and identity written into the record. A parameter so the record can be tested.
struct Stamp {
    mapping_id: String,
    device_id: String,
    local_time: String,
    unix_time: i64,
}

/// Prepares the ticket of one launch of `game`, installed in `game_dir`.
pub(super) fn prepare(
    game: &GameCatalogEntry,
    spec: &TicketSpec,
    game_dir: &Path,
    prefix: &Path,
) -> Result<Ticket> {
    let executable = game_dir.join(&spec.executable);
    if !executable.is_file() {
        bail!(
            "{}",
            ichigo_locale::fl!(
                "launch-ticket-program-missing",
                file = spec.executable.clone()
            )
        );
    }
    let data = ichigo_core::settings::data_dir();
    let now = glib::DateTime::now_local().context("reading the local time")?;
    let stamp = Stamp {
        mapping_id: random_hex(),
        device_id: device_id(&data.join("tickets").join(format!("{}.device-id", game.id)))?,
        local_time: format!("{}.000", now.format("%Y-%m-%d %H:%M:%S")?),
        unix_time: now.to_unix(),
    };
    let helper = data.join("tools").join("ichigo-ticket.exe");
    install_helper(&helper)?;
    let ticket = build(spec, game_dir, helper, &stamp)?;
    if let Some(letter) = spec.drive {
        link_drive(prefix, letter, game_dir)?;
    }
    Ok(ticket)
}

fn build(spec: &TicketSpec, game_dir: &Path, helper: PathBuf, stamp: &Stamp) -> Result<Ticket> {
    // With a drive the game sees `G:\...`; without one, the usual `Z:` path.
    let short_game_dir = match spec.drive {
        Some(letter) => format!("{}:", letter.to_ascii_uppercase()),
        None => format!("Z:{}", game_dir.to_string_lossy().replace('/', "\\")),
    };
    let mapping = format!("{}{}", spec.mapping_prefix, stamp.mapping_id);
    let key = encrypt(spec, mapping.as_bytes())?;
    let cipher_key = BASE64.encode(&spec.key);
    let timestamp = stamp.unix_time.to_string();
    let values = [
        ("{key}", key.as_str()),
        ("{game_dir}", short_game_dir.as_str()),
        ("{device_id}", stamp.device_id.as_str()),
        ("{datetime}", stamp.local_time.as_str()),
        ("{timestamp}", timestamp.as_str()),
        ("{cipher_key_base64}", cipher_key.as_str()),
    ];
    let expand = |template: &str| {
        values
            .iter()
            .fold(template.to_owned(), |text, (name, value)| {
                text.replace(name, value)
            })
    };

    let record: serde_json::Map<String, Value> = spec
        .payload
        .iter()
        .map(|(name, value)| (name.clone(), fill(value, stamp.unix_time, &expand)))
        .collect();
    let payload = encrypt(spec, &serde_json::to_vec(&record)?)?;
    // The record is followed by a NUL inside the mapping.
    if payload.len() >= spec.mapping_size as usize {
        bail!(
            "the launcher ticket is too large ({} bytes, limit {})",
            payload.len(),
            spec.mapping_size
        );
    }

    let executable = format!("{short_game_dir}\\{}", spec.executable.replace('/', "\\"));
    let args = std::iter::once(executable)
        .chain(spec.args.iter().map(|arg| expand(arg)))
        .collect();
    let env = vec![
        ("ICHIGO_TICKET_NAME".to_owned(), mapping),
        (PAYLOAD_VARIABLE.to_owned(), payload),
        (
            "ICHIGO_TICKET_SIZE".to_owned(),
            spec.mapping_size.to_string(),
        ),
        (
            "ICHIGO_TICKET_CWD".to_owned(),
            format!("{short_game_dir}\\"),
        ),
    ];
    Ok(Ticket { helper, args, env })
}

/// Makes `<letter>:` of the prefix point at `target`. Proton creates `c:` and `z:` only when
/// they are missing, so this also works before the prefix's first run.
fn link_drive(prefix: &Path, letter: char, target: &Path) -> Result<()> {
    let devices = prefix.join("dosdevices");
    std::fs::create_dir_all(&devices).with_context(|| format!("creating {}", devices.display()))?;
    let link = devices.join(format!("{letter}:"));
    match std::fs::symlink_metadata(&link) {
        Ok(found) if found.file_type().is_symlink() => {
            std::fs::remove_file(&link).with_context(|| format!("replacing {}", link.display()))?
        }
        Ok(_) => bail!("{} exists and is not a drive link", link.display()),
        Err(_) => {}
    }
    std::os::unix::fs::symlink(target, &link)
        .with_context(|| format!("linking {} to {}", link.display(), target.display()))
}

/// A value of the record with its placeholders replaced, however deeply they are nested.
fn fill(value: &Value, unix_time: i64, expand: &dyn Fn(&str) -> String) -> Value {
    match value {
        // A number stays a number.
        Value::String(text) if text == "{timestamp}" => Value::from(unix_time),
        Value::String(text) => Value::from(expand(text)),
        Value::Array(items) => items
            .iter()
            .map(|item| fill(item, unix_time, expand))
            .collect(),
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(name, item)| (name.clone(), fill(item, unix_time, expand)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// AES-CBC with PKCS#7 padding, as base64.
fn encrypt(spec: &TicketSpec, plain: &[u8]) -> Result<String> {
    let (key, iv) = (spec.key.as_bytes(), spec.iv.as_bytes());
    let invalid = |_| anyhow!("the launcher ticket has a key or iv of the wrong size");
    let cipher = match key.len() {
        16 => cbc::Encryptor::<aes::Aes128>::new_from_slices(key, iv)
            .map_err(invalid)?
            .encrypt_padded_vec_mut::<Pkcs7>(plain),
        24 => cbc::Encryptor::<aes::Aes192>::new_from_slices(key, iv)
            .map_err(invalid)?
            .encrypt_padded_vec_mut::<Pkcs7>(plain),
        _ => cbc::Encryptor::<aes::Aes256>::new_from_slices(key, iv)
            .map_err(invalid)?
            .encrypt_padded_vec_mut::<Pkcs7>(plain),
    };
    Ok(BASE64.encode(cipher))
}

/// 32 random hexadecimal digits.
fn random_hex() -> String {
    glib::uuid_string_random().replace('-', "")
}

/// The id this installation reports for a game: made once, then kept.
fn device_id(path: &Path) -> Result<String> {
    if let Ok(stored) = std::fs::read_to_string(path) {
        let stored = stored.trim();
        if stored.len() >= 32 && stored.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Ok(stored.to_owned());
        }
    }
    let id: String = random_hex()
        .chars()
        .chain(random_hex().chars())
        .take(36)
        .collect();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    std::fs::write(path, &id).with_context(|| format!("writing {}", path.display()))?;
    Ok(id)
}

/// Writes the helper unless the copy on disk is already this one (an update replaces it).
fn install_helper(path: &Path) -> Result<()> {
    if std::fs::read(path).is_ok_and(|current| current == HELPER) {
        return Ok(());
    }
    let staged = path.with_extension("new");
    path.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&staged, HELPER))
        .and_then(|()| std::fs::rename(&staged, path))
        .with_context(|| format!("installing {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ticket of a made-up game: the mechanism knows no particular one.
    fn spec() -> TicketSpec {
        TicketSpec {
            executable: "Bin/Win64/Game.exe".into(),
            drive: Some('g'),
            mapping_prefix: "Game_".into(),
            mapping_size: 2048,
            key: "0123456789abcdefghijklmn".into(),
            iv: "nmlkjihgfedcba98".into(),
            args: vec!["-Key={key}".into(), "-Plain".into()],
            payload: serde_json::json!({
                "InstallDir": "{game_dir}\\Data",
                "Ticket": "|{datetime}|{cipher_key_base64}",
                "Timestamp": "{timestamp}",
                "Nested": {"Ids": ["{device_id}"], "Flag": true},
            })
            .as_object()
            .unwrap()
            .clone(),
        }
    }

    fn stamp() -> Stamp {
        Stamp {
            mapping_id: "0123456789abcdef0123456789abcdef".into(),
            device_id: "a".repeat(36),
            local_time: "2026-12-31 10:57:04.000".into(),
            unix_time: 1_798_711_024,
        }
    }

    fn decrypt(spec: &TicketSpec, text: &str) -> Vec<u8> {
        use aes::cipher::BlockDecryptMut;
        cbc::Decryptor::<aes::Aes192>::new_from_slices(spec.key.as_bytes(), spec.iv.as_bytes())
            .unwrap()
            .decrypt_padded_vec_mut::<Pkcs7>(&BASE64.decode(text).unwrap())
            .unwrap()
    }

    // The expected text was produced independently:
    // printf 'Game_0123456789abcdef0123456789abcdef' |
    //   openssl enc -aes-192-cbc -K <key as hex> -iv <iv as hex> -base64 -A
    #[test]
    fn the_encryption_matches_openssl() {
        let text = encrypt(&spec(), b"Game_0123456789abcdef0123456789abcdef").unwrap();
        assert_eq!(
            text,
            "JKmGCmFDqYYkmfODM4qlRybw5rs+nmy++vPhQNCV+bobyoSmcswxO4R5qAmqwukw"
        );
    }

    #[test]
    fn the_game_is_started_from_the_short_drive_with_its_key() {
        let spec = spec();
        let dir = Path::new("/data/games/My Game");
        let ticket = build(&spec, dir, "/tools/helper.exe".into(), &stamp()).unwrap();
        assert_eq!(ticket.args[0], "G:\\Bin\\Win64\\Game.exe");
        let key = ticket.args[1].strip_prefix("-Key=").unwrap();
        assert_eq!(ticket.args[2], "-Plain");
        let env: std::collections::HashMap<_, _> = ticket.env.into_iter().collect();
        assert_eq!(
            decrypt(&spec, key),
            env["ICHIGO_TICKET_NAME"].as_bytes(),
            "the key names the mapping"
        );
        assert_eq!(env["ICHIGO_TICKET_CWD"], "G:\\");
        assert_eq!(env["ICHIGO_TICKET_SIZE"], "2048");

        let record: Value =
            serde_json::from_slice(&decrypt(&spec, &env[PAYLOAD_VARIABLE])).unwrap();
        assert_eq!(
            record,
            serde_json::json!({
                "InstallDir": "G:\\Data",
                "Ticket": "|2026-12-31 10:57:04.000|MDEyMzQ1Njc4OWFiY2RlZmdoaWprbG1u",
                "Timestamp": 1_798_711_024,
                "Nested": {"Ids": ["a".repeat(36)], "Flag": true},
            })
        );
    }

    #[test]
    fn without_a_drive_the_game_sees_its_full_path() {
        let mut spec = spec();
        spec.drive = None;
        let dir = Path::new("/data/My Game");
        let ticket = build(&spec, dir, "/h".into(), &stamp()).unwrap();
        assert_eq!(ticket.args[0], "Z:\\data\\My Game\\Bin\\Win64\\Game.exe");
    }

    #[test]
    fn a_record_that_does_not_fit_is_refused() {
        let mut spec = spec();
        spec.mapping_size = 64;
        assert!(build(&spec, Path::new("/g"), "/h".into(), &stamp()).is_err());
    }

    #[test]
    fn the_drive_link_follows_the_game_folder() {
        let dir = std::env::temp_dir().join(format!("ichigo-drive-{}", random_hex()));
        let prefix = dir.join("pfx");
        for game in ["first", "moved"] {
            link_drive(&prefix, 'g', &dir.join(game)).unwrap();
            assert_eq!(
                std::fs::read_link(prefix.join("dosdevices/g:")).unwrap(),
                dir.join(game)
            );
        }
        // Something that is not a link is never removed.
        std::fs::write(prefix.join("dosdevices/e:"), b"x").unwrap();
        assert!(link_drive(&prefix, 'e', &dir).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_device_id_is_made_once_and_the_helper_is_refreshed() {
        let dir = std::env::temp_dir().join(format!("ichigo-ticket-{}", random_hex()));
        let file = dir.join("game.device-id");
        let first = device_id(&file).unwrap();
        assert_eq!(first.len(), 36);
        assert_eq!(device_id(&file).unwrap(), first);

        let helper = dir.join("tools").join("helper.exe");
        install_helper(&helper).unwrap();
        std::fs::write(&helper, b"old").unwrap();
        install_helper(&helper).unwrap();
        assert_eq!(std::fs::read(&helper).unwrap(), HELPER);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
