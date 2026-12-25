//! Reads environment variables out of text that a user pasted into the variable box of the game
//! settings, so that `PROTON_DXVK_GPLASYNC=1 WINE_USE_TAKE_FOCUS=1 %command%` becomes two rows.
//!
//! This is a convenience for copy and paste, never a validation of what the user types by hand:
//! when the text is not entirely made of assignments, [`parse_assignments`] returns `None` and the
//! caller leaves the text exactly as it is. A paste is never applied halfway.
//!
//! Format, in the order the rules apply:
//!
//! * Assignments are separated by white space (spaces, tabs, new lines) or by `;`.
//! * An assignment is `NAME=VALUE`. `NAME` is a letter or `_`, then letters, digits or `_`.
//!   `VALUE` is everything after the first `=` up to the next separator: it may be empty, hold
//!   commas, more `=` signs or backslashes (`WINEDLLOVERRIDES=dxgi=n,b`, `C:\Games`).
//! * Single or double quotes keep separators inside a value (`WINEDLLOVERRIDES="a=n;b=d"`,
//!   `TITLE='My Game'`). They are removed from the result. An unterminated quote is invalid.
//! * A leading `env` and any `%command%` (any letter case) are ignored. Steam's launch options
//!   put the game's own arguments after `%command%`, and the launcher has a separate field for
//!   those, so everything after `%command%` is ignored too.
//! * A name given twice keeps the position of the first and the value of the last, like the
//!   settings do when they are saved.
//! * Any other word (`hello`, `-windowed`, `1FOO=1`) makes the whole text invalid.

/// Parses `text` into `(name, value)` pairs in order of appearance, or `None` when `text` is not
/// a list of environment assignments (see the module documentation).
pub fn parse_assignments(text: &str) -> Option<Vec<(String, String)>> {
    let mut assignments: Vec<(String, String)> = Vec::new();
    for (index, token) in tokens(text)?.into_iter().enumerate() {
        if token.eq_ignore_ascii_case("%command%") {
            break;
        }
        if index == 0 && token == "env" {
            continue;
        }
        let (name, value) = token.split_once('=')?;
        if !is_valid_name(name) {
            return None;
        }
        match assignments.iter_mut().find(|(known, _)| known == name) {
            Some(existing) => existing.1 = value.to_string(),
            None => assignments.push((name.to_string(), value.to_string())),
        }
    }
    (!assignments.is_empty()).then_some(assignments)
}

/// Whether `name` can be an environment variable name: `[A-Za-z_][A-Za-z0-9_]*`.
pub fn is_valid_name(name: &str) -> bool {
    let mut characters = name.chars();
    matches!(characters.next(), Some(first) if first.is_ascii_alphabetic() || first == '_')
        && characters.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Splits on white space and `;` outside quotes, removing the quotes. `None` for an unterminated
/// quote. Empty tokens (`;;`, a trailing `;`) are dropped; an empty quoted value is kept.
fn tokens(text: &str) -> Option<Vec<String>> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut started = false;
    let mut quote: Option<char> = None;
    for character in text.chars() {
        match quote {
            Some(open) if character == open => quote = None,
            Some(_) => current.push(character),
            None if character == '"' || character == '\'' => {
                quote = Some(character);
                started = true;
            }
            None if character.is_whitespace() || character == ';' => {
                if started {
                    tokens.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            None => {
                current.push(character);
                started = true;
            }
        }
    }
    if quote.is_some() {
        return None;
    }
    if started {
        tokens.push(current);
    }
    Some(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(text: &str) -> Option<Vec<(&'static str, &'static str)>> {
        // Leaks a few bytes per call, which is fine in a test and keeps the table below readable.
        parse_assignments(text).map(|found| {
            found
                .into_iter()
                .map(|(name, value)| {
                    (
                        &*Box::leak(name.into_boxed_str()),
                        &*Box::leak(value.into_boxed_str()),
                    )
                })
                .collect()
        })
    }

    #[test]
    fn one_assignment() {
        assert_eq!(
            pairs("PROTON_DXVK_GPLASYNC=1"),
            Some(vec![("PROTON_DXVK_GPLASYNC", "1")])
        );
    }

    #[test]
    fn the_value_may_hold_commas_equals_signs_and_backslashes() {
        assert_eq!(
            pairs("WINEDLLOVERRIDES=dxgi=n,b"),
            Some(vec![("WINEDLLOVERRIDES", "dxgi=n,b")])
        );
        assert_eq!(pairs(r"GAMES=C:\Games"), Some(vec![("GAMES", r"C:\Games")]));
        assert_eq!(pairs("A=b=c=d"), Some(vec![("A", "b=c=d")]));
    }

    #[test]
    fn an_empty_value_is_allowed() {
        assert_eq!(pairs("FOO="), Some(vec![("FOO", "")]));
        assert_eq!(
            pairs("FOO='' BAR=\"\""),
            Some(vec![("FOO", ""), ("BAR", "")])
        );
    }

    #[test]
    fn several_assignments_split_on_white_space() {
        assert_eq!(
            pairs("PROTON_DXVK_GPLASYNC=1 WINE_USE_TAKE_FOCUS=1 WINE_DISABLE_DISCONNECT=1"),
            Some(vec![
                ("PROTON_DXVK_GPLASYNC", "1"),
                ("WINE_USE_TAKE_FOCUS", "1"),
                ("WINE_DISABLE_DISCONNECT", "1"),
            ])
        );
        assert_eq!(
            pairs("A=1\tB=2\nC=3   D=4"),
            Some(vec![("A", "1"), ("B", "2"), ("C", "3"), ("D", "4")])
        );
    }

    #[test]
    fn semicolons_separate_too_alone_or_mixed_with_spaces() {
        assert_eq!(
            pairs("PROTON_DXVK_GPLASYNC=1;WINE_USE_TAKE_FOCUS=1"),
            Some(vec![
                ("PROTON_DXVK_GPLASYNC", "1"),
                ("WINE_USE_TAKE_FOCUS", "1")
            ])
        );
        assert_eq!(
            pairs("A=1; B=2 ;C=3;;"),
            Some(vec![("A", "1"), ("B", "2"), ("C", "3")])
        );
    }

    #[test]
    fn command_is_ignored_wherever_it_closes_the_list() {
        let expected = Some(vec![("A", "1"), ("B", "2")]);
        assert_eq!(pairs("A=1 B=2 %command%"), expected);
        assert_eq!(pairs("A=1 B=2 %COMMAND%"), expected);
        assert_eq!(pairs("A=1;B=2;%command%"), expected);
        assert_eq!(
            pairs("%command% A=1 B=2"),
            None,
            "nothing before it: no assignment"
        );
    }

    #[test]
    fn game_arguments_after_command_are_ignored() {
        assert_eq!(
            pairs("A=1 %command% -windowed -popupwindow"),
            Some(vec![("A", "1")])
        );
    }

    #[test]
    fn a_leading_env_is_ignored() {
        assert_eq!(
            pairs("env A=1 B=2 %command%"),
            Some(vec![("A", "1"), ("B", "2")])
        );
        assert_eq!(pairs("A=1 env B=2"), None, "env is only a prefix");
    }

    #[test]
    fn quotes_keep_separators_inside_a_value_and_are_removed() {
        assert_eq!(
            pairs(r#"WINEDLLOVERRIDES="dxgi=n;d3d11=n" B=2"#),
            Some(vec![("WINEDLLOVERRIDES", "dxgi=n;d3d11=n"), ("B", "2")])
        );
        assert_eq!(
            pairs("TITLE='My Game' B=2"),
            Some(vec![("TITLE", "My Game"), ("B", "2")])
        );
        assert_eq!(pairs(r#""A=1 2""#), Some(vec![("A", "1 2")]));
        assert_eq!(
            pairs(r#"A="it's" B='say "hi"'"#),
            Some(vec![("A", "it's"), ("B", r#"say "hi""#)])
        );
    }

    #[test]
    fn an_unterminated_quote_is_invalid() {
        assert_eq!(pairs(r#"A="1 B=2"#), None);
        assert_eq!(pairs("A='1"), None);
    }

    #[test]
    fn a_repeated_name_keeps_its_first_place_and_its_last_value() {
        assert_eq!(pairs("A=1 B=2 A=3"), Some(vec![("A", "3"), ("B", "2")]));
    }

    #[test]
    fn anything_that_is_not_an_assignment_makes_the_whole_text_invalid() {
        for text in [
            "",
            "   ",
            ";",
            "hello",
            "FOO",
            "A=1 hello",
            "A=1 -windowed",
            "=1",
            "1FOO=1",
            "FOO-BAR=1",
            "FOO.BAR=1",
            "A =1",
            "A= 1 B",
            "%command%",
        ] {
            assert_eq!(pairs(text), None, "{text:?}");
        }
    }

    #[test]
    fn names_follow_the_environment_variable_shape() {
        for valid in ["A", "_", "_A1", "PROTON_DXVK_GPLASYNC", "lower_case"] {
            assert!(is_valid_name(valid), "{valid}");
        }
        for invalid in ["", "1A", "A-B", "A B", "A=", "Ä"] {
            assert!(!is_valid_name(invalid), "{invalid}");
        }
    }
}
