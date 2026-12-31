# Screenshots

One key takes a screenshot of the game being played and files it by game. The rules are in
`ichigo_core::screenshot` (tests included); the desktop side is `ichigo-ui/src/screenshot_service.rs`.

## Where it goes

`<base>/<game>/<game> <yyyy-mm-dd hh-mm-ss>.png`. `<base>` is the folder chosen in the preferences
(a box that can be typed in, plus a chooser) and `Pictures/Ichigo` while it is empty. A
second shot in the same second gets ` (2)`; nothing is ever overwritten.

**Folders are created by the first screenshot and by nothing else.** Choosing or leaving the
default folder creates nothing; a user who never presses the key never gets `Ichigo`. The
first screenshot of Genshin Impact creates `<base>` (if missing) and `Genshin Impact`; another game
gets its folder with its own first screenshot. (`screenshot::store` is the only code that creates
them, and a test fails if a folder appears earlier.)

## Which game

The game launched last that is still running (`GameLauncher::last_launched`, from the launch order
kept in `RUNNING_GAMES`), read when the key is pressed. With one game that is the game; with
several at once it is the most recently started one, not the one with the focus (the launcher
cannot know which window has it). With none running, or a game outside the catalog, the folder is
`Unknown`. The name comes from the catalog title, cleaned for file systems (`Honkai: Star Rail`
becomes `Honkai Star Rail`).

## The key

Stored in the preferences as text of the freedesktop shortcuts form (`F12`, `CTRL+F12`). It works
while a game has the focus only through the **GlobalShortcuts portal**, so the desktop owns the
binding: the stored key is a *preferred* trigger. Some desktops keep the key the user assigned
there earlier; the preferences show what the desktop reports (machine 9 of
[STATE_MACHINES.md](STATE_MACHINES.md)). The shortcut is registered when the first game starts, not
at launcher start, and registered again when the key is changed. A desktop without the portal
leaves the key unusable and the preferences say so.

## Turning it off

The preferences have a switch, on by default (`screenshot_enabled`). When it is off the launcher
asks the desktop for no shortcut, and releases the one it holds when the preferences are saved
(so the key is not taken from the game). The folder and key rows are greyed out and keep their
values. Turning it on while a game runs registers the shortcut at once.
`screenshot::shortcut_change` decides this (tests included).

## The picture, and permissions

The **Screenshot portal** takes the picture (no dialog) and returns a file, which is moved into
the game's folder; the user gets a notification with the path, or with the reason it failed. The
destination is checked with `access::diagnose` first, so a folder the Flatpak sandbox does not
share is reported like any game folder (see [PERMISSIONS.md](PERMISSIONS.md)).

The Flatpak manifests share `xdg-pictures` so that the portal's file and the default folder are
reachable. This is wider than `Pictures/Ichigo` on purpose: `:create` on that folder would
make it exist from the first start, which breaks the rule above. A folder chosen elsewhere needs
its own permission, as any other.

The desktop's file is read-only (`0444`) and often arrives through the document portal. The stored
file gets the owner's write bit (`0644`), and when the path is a portal one the same file is looked
up on the host (`access::portal_host_path`) and *that* is moved, so no second copy stays in
Pictures; only when the host path is not reachable is the portal file copied and left behind (the
log says so).

A failure names its step (`StoreStep`: find the file, create the folder, place the file) and the path, so
"Permission denied" says whether the folder or the file is the problem. The file is copied and the
desktop's original is removed only when it can be: an original that cannot be removed is not a
failed screenshot.
