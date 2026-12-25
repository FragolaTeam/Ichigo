//! The game's *command prefix*: what the user types in front of the launch (`taskset -c 0-7`,
//! `MANGOHUD_CONFIG=fps_only mangohud`, `gamemoderun %command% -windowed`, ...).
//!
//! The prefix is never given to a shell: it is split into words ([`split_command`]) and run with
//! `exec`, so nothing is expanded or interpreted. What this module adds on top is the part of the
//! shell's behaviour people expect from a Steam-style launch option, without the shell:
//!
//! * **Leading `NAME=value` words** become environment variables of the game instead of being
//!   executed as a program (`FOO=1 taskset -c 0-7` would otherwise fail with "No such file").
//! * **`%command%`** marks where the game goes, as in Steam. Words before it are the prefix and
//!   words after it are extra arguments for the game executable (`mangohud %command% -windowed`).
//!   Without the placeholder the whole text is the prefix.
//! * **Preload scripts are replaced, not run.** `mangohud` and `gamemoderun` are shell scripts
//!   that put `LD_PRELOAD=lib....so` on everything they start. In front of the Steam Linux
//!   Runtime / pressure-vessel chain the preload lands in the runtime's own helpers, which then
//!   crash with a segmentation fault a second after starting. A word whose file name is
//!   `mangohud` (bare or as a path such as `/usr/bin/mangohud`) is therefore removed, together
//!   with the `--dlsym` flag of that script, and MangoHud is enabled as a Vulkan layer instead
//!   (`MANGOHUD=1`, the same thing AAGL does). `gamemoderun` is removed and the launcher's own
//!   GameMode support is used.

use std::ffi::OsString;

use ichigo_games::library::split_command;

/// Where the game goes in the prefix, as in Steam's launch options.
const COMMAND_PLACEHOLDER: &str = "%command%";

/// A command prefix, ready to be merged into a launch.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct CommandPrefix {
    /// The programs and arguments that wrap the launch, without the preload scripts.
    pub program: Vec<OsString>,
    /// Leading `NAME=value` words, in the order they were written.
    pub env: Vec<(String, String)>,
    /// Words after `%command%`: extra arguments for the game executable.
    pub game_args: Vec<OsString>,
    /// The prefix asked for MangoHud (the `mangohud` script was removed).
    pub mangohud: bool,
    /// The prefix asked for GameMode (the `gamemoderun` script was removed).
    pub gamemode: bool,
}

/// The preload scripts that are replaced instead of run.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PreloadScript {
    MangoHud,
    GameMode,
}

/// `NAME=value` with a name a process environment can hold. A word that merely contains `=`
/// elsewhere (`--opt=value`, `./a=b`) is not an assignment.
fn assignment(word: &str) -> Option<(&str, &str)> {
    let (name, value) = word.split_once('=')?;
    let mut chars = name.chars();
    let first = chars.next()?;
    let valid = (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    valid.then_some((name, value))
}

/// Is this word the `mangohud` / `gamemoderun` script? Only the file name counts, so
/// `/usr/bin/mangohud` is recognised too, while options (`--config=/x/mangohud`) and
/// assignments (`MANGOHUD_CONFIG=...`) never are.
fn preload_script(word: &str) -> Option<PreloadScript> {
    if word.starts_with('-') || word.contains('=') {
        return None;
    }
    match word.rsplit('/').next()? {
        "mangohud" => Some(PreloadScript::MangoHud),
        "gamemoderun" => Some(PreloadScript::GameMode),
        _ => None,
    }
}

impl CommandPrefix {
    /// Parses the text typed in the settings.
    pub(super) fn parse(text: &str) -> Self {
        Self::from_words(&split_command(text))
    }

    pub(super) fn from_words(words: &[String]) -> Self {
        let (before, after) = match words.iter().position(|word| word == COMMAND_PLACEHOLDER) {
            Some(index) => (&words[..index], &words[index + 1..]),
            None => (words, &[][..]),
        };
        let mut prefix = Self::default();

        let mut rest = before;
        while let Some((word, tail)) = rest.split_first() {
            let Some((name, value)) = assignment(word) else {
                break;
            };
            prefix.env.push((name.to_owned(), value.to_owned()));
            rest = tail;
        }

        let mut words = rest.iter().peekable();
        while let Some(word) = words.next() {
            match preload_script(word) {
                Some(PreloadScript::MangoHud) => {
                    prefix.mangohud = true;
                    // The script's only flag; it just picks the preload variant that is not used.
                    if words.peek().is_some_and(|next| next.as_str() == "--dlsym") {
                        words.next();
                    }
                }
                Some(PreloadScript::GameMode) => prefix.gamemode = true,
                None => prefix.program.push(OsString::from(word)),
            }
        }

        // A second placeholder has no meaning: the game only runs once.
        prefix.game_args = after
            .iter()
            .filter(|word| word.as_str() != COMMAND_PLACEHOLDER)
            .map(OsString::from)
            .collect();
        prefix
    }

    /// The program that has to exist for the launch to start (`None` for an empty prefix).
    pub(super) fn first_program(&self) -> Option<&OsString> {
        self.program.first()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    fn env(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn an_empty_prefix_changes_nothing() {
        assert_eq!(CommandPrefix::parse(""), CommandPrefix::default());
        assert_eq!(CommandPrefix::parse("   "), CommandPrefix::default());
        assert_eq!(CommandPrefix::default().first_program(), None);
    }

    #[test]
    fn mangohud_in_any_spelling_leaves_the_prefix() {
        for text in [
            "mangohud",
            "mangohud --dlsym",
            "/usr/bin/mangohud",
            "/usr/bin/mangohud --dlsym",
            "/app/lib/extensions/vulkan/MangoHud/bin/mangohud",
        ] {
            let prefix = CommandPrefix::parse(text);
            assert!(prefix.mangohud, "{text}");
            assert!(prefix.program.is_empty(), "{text}");
        }
    }

    #[test]
    fn the_rest_of_the_prefix_keeps_working_in_any_order() {
        let parse = CommandPrefix::parse;
        assert_eq!(
            parse("taskset -c 0-7 mangohud --dlsym").program,
            os(&["taskset", "-c", "0-7"])
        );
        assert_eq!(
            parse("mangohud taskset -c 0-7").program,
            os(&["taskset", "-c", "0-7"])
        );
        assert_eq!(
            parse("nice -n 5 mangohud ionice -c 3").program,
            os(&["nice", "-n", "5", "ionice", "-c", "3"])
        );
        let with_env = parse("env MANGOHUD_CONFIG=fps mangohud");
        assert_eq!(with_env.program, os(&["env", "MANGOHUD_CONFIG=fps"]));
        assert!(with_env.mangohud);
    }

    #[test]
    fn things_that_only_look_like_mangohud_are_left_alone() {
        for text in [
            "mangohud-custom",
            "mymangohud",
            "mangohud.sh",
            "--config=/home/me/mangohud",
            "MANGOHUD_CONFIG=fps",
            "MANGOHUD=1",
        ] {
            let prefix = CommandPrefix::parse(text);
            assert!(!prefix.mangohud, "{text}");
        }
        assert_eq!(
            CommandPrefix::parse("--config=/x/mangohud").program,
            os(&["--config=/x/mangohud"])
        );
    }

    #[test]
    fn gamemoderun_is_replaced_by_the_launchers_own_gamemode() {
        let prefix = CommandPrefix::parse("gamemoderun taskset -c 0-3");
        assert!(prefix.gamemode);
        assert_eq!(prefix.program, os(&["taskset", "-c", "0-3"]));
        assert!(CommandPrefix::parse("/usr/bin/gamemoderun").gamemode);
        assert!(!CommandPrefix::parse("gamemoded").gamemode);
    }

    #[test]
    fn leading_assignments_become_environment() {
        let prefix =
            CommandPrefix::parse("MANGOHUD_CONFIG=fps_only,no_display FOO=\"a b\" taskset -c 0-7");
        assert_eq!(
            prefix.env,
            env(&[("MANGOHUD_CONFIG", "fps_only,no_display"), ("FOO", "a b")])
        );
        assert_eq!(prefix.program, os(&["taskset", "-c", "0-7"]));
        // Only the leading ones: after the program an assignment is that program's argument.
        let late = CommandPrefix::parse("env FOO=1 taskset");
        assert!(late.env.is_empty());
        assert_eq!(late.program, os(&["env", "FOO=1", "taskset"]));
        // A lone assignment is only environment: there is no program to run.
        let alone = CommandPrefix::parse("DXVK_ASYNC=1");
        assert_eq!(alone.env, env(&[("DXVK_ASYNC", "1")]));
        assert_eq!(alone.first_program(), None);
    }

    #[test]
    fn words_that_are_not_names_are_not_assignments() {
        assert_eq!(assignment("FOO=bar"), Some(("FOO", "bar")));
        assert_eq!(assignment("_x1="), Some(("_x1", "")));
        assert_eq!(assignment("A=b=c"), Some(("A", "b=c")));
        for word in ["=x", "1A=x", "--opt=1", "a-b=1", "./a=b", "plain", ""] {
            assert_eq!(assignment(word), None, "{word:?}");
        }
    }

    #[test]
    fn the_placeholder_splits_prefix_and_game_arguments() {
        let prefix =
            CommandPrefix::parse("mangohud taskset -c 0-7 %command% -windowed -screen-width 1280");
        assert!(prefix.mangohud);
        assert_eq!(prefix.program, os(&["taskset", "-c", "0-7"]));
        assert_eq!(
            prefix.game_args,
            os(&["-windowed", "-screen-width", "1280"])
        );

        let only_placeholder = CommandPrefix::parse("%command%");
        assert_eq!(only_placeholder, CommandPrefix::default());

        // The game runs once: extra placeholders vanish.
        let twice = CommandPrefix::parse("%command% -a %command% -b");
        assert_eq!(twice.game_args, os(&["-a", "-b"]));
    }

    #[test]
    fn quoted_words_stay_whole() {
        let prefix = CommandPrefix::parse(
            "systemd-run --user --scope -p 'MemoryMax=8G' --description=\"my game\"",
        );
        assert_eq!(
            prefix.program,
            os(&[
                "systemd-run",
                "--user",
                "--scope",
                "-p",
                "MemoryMax=8G",
                "--description=my game"
            ])
        );
    }
}
