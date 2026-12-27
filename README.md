# barkit

What widgets on the Windows 11 taskbar have in common. It came out of BudsBar and is shared by BudsBar and TwinkleBar.

| Module | What it does |
| --- | --- |
| `gfx`, `raster` | A canvas in memory: rounded shapes, text through DirectWrite, curves |
| `anim` | Moves a number smoothly to its target |
| `theme` | Colors of Windows: light, dark, high contrast, the accent color |
| `shell` | The taskbars of all monitors, the time, the registry, the clipboard |
| `neighbors` | What stands on a taskbar and where a widget fits; widgets of other programs step aside for each other |
| `startup` | Starting together with Windows |
| `res` (a crate of its own) | The icon, the version and the manifest for an exe, without the Windows SDK |

    [dependencies]
    barkit = { path = "../barkit" }

    [build-dependencies]
    barkit-res = { path = "../barkit/res" }

Rules: no dependencies besides `windows`, no timers that poll, no Direct2D.

    cargo test --lib
    cargo test --lib live -- --ignored --nocapture    # asks the real taskbar
