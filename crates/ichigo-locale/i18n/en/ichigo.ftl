# Ichigo interface strings: English (fallback language).
#
# Adding a language: create i18n/<code>/ichigo.ftl (for example i18n/fr/ or i18n/pt-BR/),
# translate the values and fill in the metadata block. No code changes are needed; the file is
# embedded at build time and offered in Preferences automatically.
#
#   language-name  - name shown in the language list, in that language
#   manifest-language - key of this language in the `assets` of the game manifests (en, es). Languages
#                    the manifests do not publish fall back to en.
#   play-language  - Google Play language code (hl) for store screenshots (en, es, fr...)
#   play-country   - Google Play country code (gl) for store screenshots (US, ES, FR...)
#   wine-locale    - locale exported to Wine/Proton prefixes while the launcher is in this language
#                    (en_US.UTF-8, es_ES.UTF-8...)
#
# Keep { $variables } unchanged. Messages missing from a translation fall back to English.

## metadata
language-name = English
manifest-language = en
play-language = en
play-country = US
wine-locale = en_US.UTF-8

## nav
nav-games = Games
nav-store = Store
nav-runners = Runners

## menu
menu-preferences = Preferences
menu-main = Main Menu
menu-open-folder = Open Launcher Folder
menu-close-launcher = Close Ichigo

## preferences
preferences-appearance = Appearance
preferences-theme-system = System
preferences-theme-light = Light
preferences-theme-dark = Dark
preferences-language-title = Language
preferences-language-system = System
preferences-language-subtitle = Language changes are applied after restarting Ichigo.
preferences-launcher = Launcher
preferences-behavior-hide = Hide launcher
preferences-behavior-title = Launcher behaviour when game runs
preferences-behavior-subtitle = Choose what Ichigo should do when a game starts.
preferences-behavior-keep-open = Keep it open
preferences-behavior-close = Close
preferences-animated-background-title = Use animated background for games
preferences-animated-background-subtitle = Use an official animated background when a game provides one.
preferences-restore-game-title = Reopen the last game on startup
preferences-restore-game-subtitle = Start on the page of the game you were viewing last time instead of the games list.
preferences-downloads = Downloads
preferences-quit-confirm-title = Confirm before closing during downloads
preferences-quit-confirm-subtitle = Ask first when closing Ichigo while a game is being installed, updated or repaired.
preferences-pause-on-launch-title = Pause downloads while playing
preferences-pause-on-launch-subtitle = Pause running downloads when a game starts so they do not compete with it for bandwidth and disk. Resume them from the game page.
preferences-runners = Runners
preferences-runners-description = Choose how the launcher keeps runners and their prefixes. A prefix is the folder where Wine stores the game's Windows environment.
preferences-screenshots = Screenshots
preferences-screenshots-enabled-title = Take screenshots with a key
preferences-screenshots-enabled-subtitle = While you play, pressing the screenshot key saves a picture of the game.
preferences-screenshots-folder-title = Screenshots folder
preferences-screenshots-folder-subtitle = Every game gets its own folder inside. Folders are created when the first screenshot is taken. Leave it empty for the default.
preferences-screenshots-folder-relative = Write a full path, starting with /. Until then the default folder is used.
preferences-screenshots-folder-choose = Choose the screenshots folder
preferences-screenshots-key-title = Screenshot key
preferences-screenshots-key-subtitle = Click the button, then press the key you want (you can hold Ctrl, Alt, Shift or Super). Esc cancels.
preferences-screenshots-key-waiting = Press a key…
screenshot-shortcut-description = Take a screenshot of the game
screenshot-saved = Screenshot saved
screenshot-failed = Could not save the screenshot
preferences-screenshots-key-active = Active in your desktop: { $trigger }
preferences-screenshots-key-unavailable = Your desktop did not accept the shortcut, so the key only works while you can reach it from the launcher.

preferences-rolling-runners-title = Updatable runners
preferences-rolling-runners-subtitle = Keep a single runner of each kind with a single prefix that carries over to every new version. Previous runners are deleted when you update.
preferences-runner-modes-title = Which mode should I use?
preferences-runner-modes-subtitle = Advantages and drawbacks of each approach
preferences-runner-mode-versioned-title = Versioned prefixes
preferences-runner-mode-versioned-body =
    Advantages
    • Every runner version has its own independent prefix, so a new runner can never break a game that works with the old one.
    • You can keep several runners and go back to an older one whenever you want.
    • A problem in one prefix never affects the others.
    Drawbacks
    • Every new runner creates a new prefix: its settings and shader cache start from scratch and it takes more disk space.
    • Old runners and prefixes pile up until you delete them by hand.
preferences-runner-mode-rolling-title = Updatable runners
preferences-runner-mode-rolling-body =
    Advantages
    • The same prefix is carried over to each new version, so the latest features and fixes of the runner are available without setting up new prefixes.
    • Only one runner of each kind is kept (one DWProton, one Proton Wineland...), which saves disk space and keeps the list tidy.
    • The prefix settings and the shader cache are kept between updates.
    Drawbacks
    • A prefix upgraded by a newer runner can not go back to an older one, so an update that does not suit a game can not be undone.
    • The previous runners are deleted on every update, so there is no old version to fall back to.
    • A prefix that was upgraded many times can accumulate problems. If that happens, recreate it from the game settings.
rolling-confirm-heading = Use updatable runners?
rolling-confirm-body =
    Only the newest runner of each kind will be kept. When a new version comes out, the game page offers to update it: the new runner is downloaded, selected for your games and every previous runner of that kind is deleted.
    
    Each kind of runner uses a single prefix (for example dwproton-rolling) that is created the first time you launch a game and carried over by updates. A prefix upgraded by a newer runner can not go back to an older one.
    
    Existing prefixes and runners are not touched until you update. Each mode keeps its own prefixes, so you can switch back at any time.
rolling-confirm-enable = Use updatable runners
quit-confirm-heading = Close Ichigo?
quit-confirm-body = A download is in progress. It will be paused and can be resumed next time.
quit-confirm-patching-heading = Close while applying patches?
quit-confirm-patching-body = Patches are being applied to the game files and this step can't be paused. If you close now, the update is cut short: the game won't be playable until you start the update again, and it will continue from where it stopped.
quit-confirm-close = Close

## common
common-cancel = Cancel
common-remove = Remove
common-add = Add
common-default = Default
common-close = Close
common-confirm = Confirm

## library
library-count = { $count ->
    [one] { $count } game in your library
   *[other] { $count } games in your library
}
library-filtered-count = { $count } of { $total } games in your library
library-back = Back to Library
library-remove = Remove from Library
library-remove-confirm-title = Remove game from Library?
library-remove-confirm-detail = The game folder is not empty. Everything inside it will be deleted.
library-remove-error = Could not remove game folder

## sorting
sort-a-z = Sorted A to Z. Click to sort Z to A
sort-z-a = Sorted Z to A. Click to sort A to Z

## store
store-add-to-library = Add to Library
store-title = Discover games
store-subtitle = A growing catalogue of games ready to be added to your Library.
store-back = Back to Store

## game
game-about = About this game
game-developer = Developer
game-publisher = Publisher
game-tags = Tags
game-play = Play
game-install = Install
game-pause = Pause
game-resume = Resume
game-running = Running
game-starting = Starting…
game-launch = Launch game
game-action-tooltip = Launch, install or resume the game
game-running-tooltip = Game is running
game-pause-download = Pause download
game-resume-download = Resume download
game-pause-update = Pause update
game-resume-update = Resume update
game-applying = Applying
game-applying-tooltip = Patches are being applied to the game files. This step can't be paused.
game-pausing = Pausing…
game-pausing-tooltip = Waiting for the download to stop safely
game-preload-tooltip = Pre-download the game update
game-preparing-preload = Preparing pre-download…
game-update = Update game
game-update-runner = Update runner
game-update-runner-tooltip = Download { $version } and delete the previous { $provider } runners
game-update-runner-generic-tooltip = Download the newest runner and delete the previous ones
game-cancel-runner-update = Cancel
game-cancel-runner-update-tooltip = Cancel the runner update
game-error-runner-update = Could not update the runner
game-error-runner-update-running = A game is running and may be using the runner. Close it and try again.
game-settings-tooltip = Game settings
game-error-download = Could not complete game download
game-error-launch = Could not launch game
game-error-update = Could not update game
game-error-runners = Could not initialize runners
game-resuming = Resuming…
game-preparing = Preparing…
game-preparing-update = Preparing update…

## progress
progress-paused = Paused
progress-patching = Applying patches
progress-verifying = Verifying
progress-downloading = Downloading
progress-installing = Installing
progress-validating = Validating
progress-finishing = Finishing
progress-preparing = Preparing

## settings
settings-title = Game Settings
settings-runtime = Runtime
settings-gamemode-title = Enable Feral GameMode
settings-gamemode-subtitle = Temporarily applies system performance optimizations while the game is running
settings-dxvk-hud-title = DXVK HUD
settings-dxvk-hud-subtitle = Choose which DXVK performance information is shown in-game
settings-dxvk-hud-none = None
settings-dxvk-hud-fps = FPS
settings-dxvk-hud-fps-frametime = FPS + Frametime
settings-dxvk-hud-fps-frametime-gpu = FPS + Frametime + GPU
settings-dxvk-hud-full = Full
settings-fsr-title = FSR (AMD FidelityFX Super Resolution)
settings-fsr-subtitle = Upscales the game when it runs at a lower resolution than your screen (needs a runner with the Wine fullscreen hack, such as Proton-GE)
settings-fsr-quality-title = FSR quality
settings-fsr-quality-subtitle = Preset used by the upscaler
settings-fsr-ultra = Ultra quality
settings-fsr-quality = Quality
settings-fsr-balanced = Balanced (default)
settings-fsr-performance = Performance
settings-sync-title = Wine synchronization
settings-sync-subtitle = NTSync is used by default when your system supports it, otherwise FSync. The selected and the actually used primitive are written to the game log
settings-sync-ntsync = NTSync
settings-sync-fsync = FSync
settings-sync-esync = ESync
settings-sync-none = None
settings-gamescope-title = Gamescope
settings-gamescope-subtitle = Run the game inside gamescope
settings-gamescope-missing-sandbox = Not available inside the Flatpak sandbox. Install the extension (flatpak install flathub org.freedesktop.Platform.VulkanLayer.gamescope)
mangohud-missing-sandbox = MangoHud is in the command prefix but is not available inside the Flatpak sandbox. Install the extension (flatpak install flathub org.freedesktop.Platform.VulkanLayer.MangoHud) or remove it from the command prefix
launch-ticket-program-missing = The game file "{ $file }" is missing, so the game cannot be started. Repair or update the game and try again
launch-prefix-program-missing = The command prefix starts with "{ $program }", but that program was not found where the game runs. Check the spelling, install it, or remove it from the command prefix
settings-gamescope-configure = Gamescope settings
settings-wayland-title = Use Wayland instead of XWayland
settings-wayland-subtitle = Runs Proton with its native Wayland driver (PROTON_ENABLE_WAYLAND=1). Experimental: some runners or games may not work with it
settings-wayland-runner-default = { $runner } already uses Wayland by default, so this option is not needed
settings-wayland-gamescope = Gamescope is on: this option only applies if "--expose-wayland" is in its extra arguments, otherwise XWayland is used
settings-wayland-missing-sandbox = The Wayland socket is not available inside the Flatpak sandbox. Grant the permission (flatpak override --user --socket=wayland io.github.FragolaTeam.Ichigo, or "Wayland windowing system" in Flatseal), restart the launcher and make sure you are in a Wayland session
gamescope-title = Gamescope settings
gamescope-display-group = Display
gamescope-auto-hint = 0 = automatic
gamescope-width = Output width
gamescope-height = Output height
gamescope-game-width = Game width
gamescope-game-height = Game height
gamescope-fps = FPS limit
gamescope-fps-unfocused = FPS limit when unfocused
gamescope-mode-title = Window mode
gamescope-mode-fullscreen = Fullscreen
gamescope-mode-borderless = Borderless
gamescope-mode-windowed = Windowed
gamescope-scaling-group = Upscaling
gamescope-filter-title = Upscaling filter
gamescope-filter-default = Default
gamescope-filter-fsr = FSR
gamescope-filter-nis = NIS
gamescope-filter-linear = Linear
gamescope-filter-nearest = Nearest
gamescope-sharpness = Sharpness
gamescope-sharpness-subtitle = 0 (sharpest) to 20 (softest). Used by FSR and NIS
gamescope-integer = Integer scaling
gamescope-integer-subtitle = Only scale by whole numbers, keeping pixels sharp
gamescope-misc-group = Other
gamescope-hdr = HDR
gamescope-grab = Force grab cursor
gamescope-extra = Extra arguments
gamescope-extra-placeholder = e.g. --mangoapp
settings-fps-title = Enable FPS unlocker
settings-fps-subtitle = Unlock the in-game frame rate limit
settings-fps-vsync-title = VSync
settings-fps-vsync-subtitle = Match the monitor refresh rate. Turn it off to choose a target FPS
settings-fps-target-title = Target FPS
settings-fps-target-subtitle = Applied by the FPS unlocker at game launch
settings-fps-custom = Custom
settings-fps-custom-title = Custom FPS
settings-fps-custom-subtitle = Exact frame rate to apply instead of a preset
settings-fps-refresh-title = Refresh delay (ms)
settings-fps-refresh-subtitle = How often the unlocker re-applies the FPS value while the game runs
settings-fps-init-title = Initial delay (ms)
settings-fps-init-subtitle = How long the unlocker waits after the game starts before looking for its FPS setting
settings-compatibility = Compatibility
settings-runner = Runner
settings-remake-prefix-title = Remake prefix
settings-remake-prefix-subtitle = Recreate the prefix for the selected runner
settings-remake-prefix-button = Remake
settings-installation = Installation
settings-location-title = Game location
settings-location-choose = Choose folder
settings-location-dialog = Choose Game Location
settings-repair-title = Repair Game
settings-repair-subtitle = Verify the installed files and redownload damaged or missing data
settings-repair-running = Repairing…
settings-repair-done = Repair completed
settings-repair-done-detail = The game files were verified and repaired successfully.
settings-repair-failed = Repair failed
settings-env-title = Environment Variables
settings-env-add = Add Environment Variable
settings-env-value = Value
settings-env-variable = Variable
settings-env-remove = Remove variable

## status
status-fetching-manifest = Fetching game manifest…
status-fetching-repair-manifest = Fetching repair manifest…
status-fetching-preload-manifest = Resolving pre-download…
status-installing = Installing { $name } ({ $current }/{ $total })
status-downloading = Downloading { $name } ({ $current }/{ $total })
status-patching = Patching { $name } ({ $current }/{ $total })
status-repairing = Repairing { $name } ({ $current }/{ $total })
status-preloading = Pre-downloading { $name } ({ $current }/{ $total })
runner-update-preparing = Preparing runner update…
runner-update-downloading = Downloading { $name } · { $done } / { $total } · { $speed }/s
runner-update-downloading-unknown = Downloading { $name } · { $done } · { $speed }/s
runner-update-extracting = Extracting { $name }…
runner-update-removing = Removing previous runners…
runner-update-cancelling = Cancelling…
runner-update-cancelling-tooltip = Waiting for the runner update to stop

## game portal
portal-loading-title = Loading games
portal-loading-body = Getting the list of games from the game portal…
portal-error-title = Could not load the games
portal-error-body = The game portal could not be reached and there is no saved copy yet. Check your connection and try again. ({ $error })
portal-empty-title = No games available
portal-empty-body = The game portal does not list any game right now.
portal-retry = Try again

## runners
runners-title = Compatibility Runners
runners-subtitle = Install and manage the Wine/Proton runners used to launch your games.
runners-show-all = Show All
runners-show-all-count = Show All ({ $count })
runners-cancel = Cancel download

## settings pages and groups
settings-page-general = General
settings-page-runner = Runner
settings-page-graphics = Graphics
settings-page-performance = Performance
settings-page-advanced = Advanced
settings-group-performance = GameMode
settings-group-fps = FPS unlocker
settings-group-graphics = Graphics
settings-group-upscaling = Upscaling
settings-group-gamescope = Gamescope
settings-group-sync = Synchronization
settings-sync-detected = NTSync is available on this system and is used by default.
settings-sync-not-detected = NTSync is not available on this system (it needs Linux 6.14+ with the ntsync module), so FSync is used by default.

## game settings
settings-launch-group = Launch
settings-launch-args-title = Launch arguments
settings-launch-args-subtitle = Extra command-line arguments passed to the game executable
settings-launch-args-placeholder = e.g. -popupwindow
settings-wrapper-title = Command prefix
settings-wrapper-subtitle = Program that wraps the whole launch, such as mangohud or taskset -c 0-7. FOO=1 sets a variable; %command% marks where the game goes
settings-wrapper-placeholder = e.g. mangohud
settings-dedicated-gpu-title = Use the dedicated GPU
settings-dedicated-gpu-subtitle = Asks laptops with hybrid graphics (NVIDIA Optimus, AMD) to render the game on the dedicated GPU
settings-wishes-group = Wish history
settings-wishes-description = Wish trackers import your pulls from a link that the game only creates after you open the { $screen } in game. Open it first, wait until the records load, then press Export.
settings-wishes-title = Export wish history link
settings-wishes-subtitle = Copies the link of your history to the clipboard
settings-wishes-button = Export
settings-wishes-done = Link copied
settings-wishes-done-detail = The link of your { $screen } is on the clipboard. Paste it into the import box of your wish tracker. It stops working after some time (usually a day), so import it soon. Do not share it: anyone who has it can read your history.
settings-wishes-open = Open in browser
settings-wishes-missing = Link not found
settings-wishes-missing-detail = The game has not saved the link yet. Launch { $game }, open the { $screen } and wait until the records load. Then press Export again. If it is still not found, close the game and try once more.
settings-wishes-not-installed = Game not found
settings-wishes-not-installed-detail = The game is not installed in the selected folder. Install it (or choose its folder), launch it and open the history in game, then press Export again.
settings-wishes-failed = Could not read the game's cache
settings-maintenance-group = Maintenance
settings-open-button = Open
settings-open-game-folder-title = Game folder
settings-open-game-folder-subtitle = Open the installation folder in your file manager
settings-open-prefix-title = Wine prefix folder
settings-open-prefix-subtitle = Browse the prefix of the selected runner
settings-prefix-missing = The prefix has not been created yet. It is created the first time you play
settings-open-logs-title = Game logs
settings-open-logs-subtitle = Open the folder with the log of the last launch of every game
settings-shader-cache-title = Clear shader cache
settings-shader-cache-subtitle = Deletes the compiled shaders of this game. They are rebuilt on the next launch, which can cause brief stutter
settings-shader-cache-button = Clear
settings-shader-cache-done = Shader cache cleared
settings-shader-cache-done-detail = { $size } freed.
settings-shader-cache-failed = Could not clear the shader cache
settings-proton-log-title = Proton debug log
settings-proton-log-subtitle = Writes a detailed Wine/Proton log next to the prefix. Useful for bug reports, but slows the game down a little
settings-reset-title = Reset game settings
settings-reset-subtitle = Restores every setting of this game to its default (the game files, the install folder and the runner are kept)
settings-reset-button = Reset
settings-reset-cancel = Cancel
settings-reset-confirm = Reset the settings of this game?
settings-reset-confirm-detail = Every option, including custom environment variables, goes back to its default value.

## details window
details-title = Operation details
details-info-tooltip = Show operation details
details-section-overview = Overview
details-section-steps = Steps
details-section-speed = Network speed
details-section-patches = Applying patches
details-section-log = Activity
details-row-state = State
details-row-operation = Operation
details-row-version = Target version
details-row-job = Current job
details-row-elapsed = Elapsed time
details-row-backend = Download backend
details-state-running = In progress
details-state-completed = Completed
details-state-paused = Paused
details-state-failed = Failed
details-kind-install = Installation
details-kind-update = Update
details-kind-repair = Repair
details-kind-preload = Pre-download
details-step-resolving = Fetch download info
details-step-verifying = Verify available files
details-step-downloading = Download new files
details-step-extracting = Extract files
details-step-patching = Apply patches
details-step-finalizing = Finalize
details-step-pending = Pending
details-step-skipped = Not needed
details-stat-current = Current
details-stat-average = Average
details-stat-peak = Peak
details-stat-remaining = Remaining
details-stat-downloaded = Downloaded
details-graph-waiting = Waiting for download data…
details-graph-waiting-patches = Waiting for patch data…
details-patch-current = Patch
details-patch-size = Patch size
details-patch-largest = Largest
details-patch-applied = Patched
details-job-none = Not started
details-log-started-install = Installation started
details-log-started-update = Update started
details-log-started-repair = Repair started
details-log-started-preload = Pre-download started
details-log-plan = Version { $version } via { $backend }, { $jobs } download job(s)
details-log-job = Started { $name } ({ $current }/{ $total })
details-log-cached = { $name } is already downloaded; applying it
details-log-step = Step: { $step }
details-log-completed = Finished successfully
details-log-paused = Paused by the user
details-log-failed = Failed: { $error }

## voice packs
voice-packs-heading = Voice-over languages
voice-packs-body = Choose the voice-over packages to download with { $game }. If you turn them all off, the game downloads its default voice-over the first time it starts.
## Game folder access (what the launcher can reach, and what to do when it cannot)
location-empty = No game folder is set. Choose one in the game's settings.
location-not-absolute = "{ $path }" is not a full path. Choose the folder again in the game's settings.
location-missing = The game folder "{ $path }" does not exist. If it is on a disk that is not mounted, mount it. Otherwise choose the folder again in the game's settings.
location-not-directory = "{ $path }" is a file, not a folder. Choose the game folder again in the game's settings.
location-denied = Your user is not allowed to read "{ $path }". Fix the permissions of the folder or choose another one in the game's settings.
location-readonly = "{ $path }" is read-only, and the game and the updater need to write there. Mount it read-write or choose another folder in the game's settings.
location-readonly-flatpak = The Flatpak permissions share "{ $path }" read-only, and the game and the updater need to write there. Give the launcher write access to it, or choose another folder in the game's settings.
location-outside-sandbox = "{ $path }" is outside what the Flatpak sandbox shares with Ichigo, so neither the launcher nor the game can see it. Choose the folder with the folder button in the game's settings (that shares it with the launcher), or give the launcher access to it.
location-other-app = "{ $path }" is the private data of another Flatpak app ({ $app }). Flatpak never shares that, not even with full file access. Move or copy the game somewhere else, or give the launcher access to that exact folder.
location-fix-command = To give the launcher access from a terminal, run this and start the launcher again:{ "\u000A" }{ $command }
location-portal-note = This folder is shared through the file chooser, so it only works inside this sandbox. To give the launcher normal access to it, run this and start the launcher again:{ "\u000A" }{ $command }
location-portal-note-plain = This folder is shared through the file chooser. It works, but if that share is ever removed you will have to choose the folder again.
location-headline-outside = Ichigo cannot access the game folder
location-headline-readonly = The game folder is read-only
location-headline-unusable = The game folder cannot be used
location-banner-details = Details
location-dialog-title = Game folder cannot be used
location-dialog-picked = This folder cannot be used
location-dialog-picked-detail = { $problem }{ "\u000A\u000A" }You can still keep it, but the game will not start until this is fixed.
location-choose-another = Choose Another
location-keep = Keep Anyway
location-copy-command = Copy Command
location-command-copied = Command copied
location-status-portal = Shared through the file chooser

## startup errors
startup-error-heading = Ichigo can't start
startup-error-body = The folder for the runners (Wine, Proton) could not be created, so Ichigo cannot start. Check the free disk space and the permissions of your data folder. Details: { $error }
