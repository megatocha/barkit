# barkit

What widgets on the Windows 11 taskbar have in common. It came out of BudsBar and is shared by BudsBar, TwinkleBar and QuickBar.

| Module | What it does |
| --- | --- |
| `gfx`, `raster` | A canvas in memory: rounded shapes, text through DirectWrite, curves, pictures |
| `anim` | Moves a number smoothly to its target |
| `turn` | One page of a window turns into another |
| `theme` | Colors of Windows: light, dark, high contrast, the accent color |
| `shell` | The taskbars of all monitors, the time, the registry, the clipboard |
| `neighbors` | What stands on a taskbar and where a widget fits; widgets of other programs step aside for each other and can change places |
| `startup` | Starting together with Windows |
| `update` | Updates from GitHub Releases: looks, checks the SHA-256, puts the new exe in place and restarts |
| `instance` | One running copy of a program, the second one asks it to show its window |
| `files` | The folder in `%APPDATA%`, writing settings so that a power cut leaves the old ones whole |
| `lang` | Chooses a language from the ones of Windows |
| `radio`, `bluetooth` | Events of the Bluetooth adapter, devices and their charge |
| `sound` | Kinds of sound devices and their icons: headphones, speakers, a screen, a microphone |
| `headphones` | Pictures of popular headphones and their cases, filled up to the charge. `models` finds the model by the name of a device, `looks` has the shapes |
| `res` (a crate of its own) | The icon, the version and the manifest for an exe, without the Windows SDK |

    [dependencies]
    barkit = { git = "https://github.com/megatocha/barkit" }

    [build-dependencies]
    barkit-res = { git = "https://github.com/megatocha/barkit" }

`Cargo.lock` of the program remembers the commit, `cargo update barkit barkit-res` takes the newest one. To try a change
before it is pushed, build the program with the folder next to it:

    cargo build --config "patch.'https://github.com/megatocha/barkit'.barkit.path='../barkit'"

A picture of headphones follows photos of the real ones and has no logos. The name of a look is in the settings of users,
so it never changes. BudsBar has the list of all models with their pictures, `src/catalog.rs`: a new one goes there too.

Rules: no dependencies besides `windows`, no timers that poll, no Direct2D.

    cargo test --lib
    python3 examples/looks.py <folder> [name] [--before <commit>]    # drawn headphones on a sheet, on any system
    cargo test --lib live -- --ignored --nocapture    # asks the real taskbar
