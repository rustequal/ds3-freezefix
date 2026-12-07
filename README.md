# Dark Souls III freeze tools

> **WARNING: freezefix modifies Dark Souls III in memory while the game is running. If you play ONLINE with it,
> FromSoftware's anti-cheat can detect a modified game and soft-ban your account: you are moved to a separate
> "cheater" matchmaking pool, often permanently. Use it ONLY in Steam Offline Mode, and never while connected to
> FromSoftware's servers. Use it at your own risk.**

The original Dark Souls III 1.15.2.0 has a periodic stutter. During normal gameplay a frame takes about 150 ms
(8 missed frames at 60 FPS) every 30 seconds or so. The cause is the integrity checks of the game's copy
protection: they hash large memory regions on the render thread.

| Tool | What it does |
|------|--------------|
| [freezemon](freezemon/) | External freeze monitor. Reads DXGI Present and CPU sampling events through ETW; injects nothing into the game. Logs every long frame and where the game spent that time. Use it to measure before and after the fix. |
| [freezefix](freezefix/) | Runtime fix DLL, installed as the game's `dinput8.dll` (or loaded by ModEngine2). Applies a few small in-memory patches that skip the two stalling hash loops, re-applies them whenever the protection reverts them, and blocks all network access of the game. |

## Quick start

Tip: before installing the fix, measure the integrity-check stutter with [freezemon](freezemon/) for a few minutes
in game, with a save loaded. You will see the regular ~150 ms freezes yourself, and you can measure again
afterwards to compare.

1. Switch Steam to **Offline Mode**.
2. Copy [`freezefix/bin/freezefix.dll`](freezefix/bin/freezefix.dll) into the game folder,
   `...\steamapps\common\DARK SOULS III\Game\`, and rename it to **`dinput8.dll`**.
3. If you play in Full Screen on Windows, right-click `DarkSoulsIII.exe`, open **Properties → Compatibility**,
   check **Disable fullscreen optimizations**, and click **Apply**. Keep **Full Screen** selected in the game.
   [Fullscreen Optimizations in Windows](https://devblogs.microsoft.com/directx/demystifying-full-screen-optimizations/)
4. Start the game from Steam as usual. The game reports that the network is unavailable and runs offline; that is
   expected.
5. Check `freezefix.log` next to the DLL: it should contain `patched inplace` and two `patched raw` lines (details
   in the [freezefix README](freezefix/README.md#3-check-that-it-works)).

<details>
<summary><b>Alternative: ModEngine2</b></summary>

Use this if you already play with ModEngine2, or if another mod occupies `dinput8.dll`.

1. Download ModEngine2 **2.1.0.0 or newer** from its
   [GitHub releases](https://github.com/soulsmods/ModEngine2/releases) and extract it to any folder.
2. Copy `freezefix/bin/freezefix.dll` (keep its name) into that folder, next to `config_darksouls3.toml`.
3. In `config_darksouls3.toml`, add it to `external_dlls` in the `[modengine]` section, next to any entries you
   already have:
   ```toml
   [modengine]
   external_dlls = ["freezefix.dll"]
   ```
4. If you play in Full Screen, apply **Disable fullscreen optimizations** to `DarkSoulsIII.exe` as in step 3 of
   [Quick start](#quick-start).
5. Make sure there is no freezefix `dinput8.dll` in the game folder, switch Steam to Offline Mode and start the
   game with `launchmod_darksouls3.bat`.

</details>

To uninstall, delete `dinput8.dll` from the game folder (or remove the `external_dlls` entry).

## Compatibility

- Steam `DarkSoulsIII.exe` **1.15.2.0** only. On any other version freezefix writes a line to its log and patches
  nothing.
- Installation: copy `freezefix.dll` into the game folder as `dinput8.dll`; no mod loader is needed. ModEngine2
  2.1.0.0 or newer works as well.
- While the DLL is loaded, the game has no network access at all (built in, cannot be turned off). This is a
  safety net only: still use Steam Offline Mode.
- The game files on disk are never modified. The copy protection stays fully active and keeps restoring all its
  other hooks; freezefix touches only its own patch sites.

## Repository layout

```
freezefix/  src/  bin/ (freezefix.dll)  README.md
freezemon/  src/  bin/ (freezemon.exe)  README.md
```

## Verifying the binaries (reproducible build)

The binaries in `bin/` can be rebuilt byte for byte from this source, so you can check that they contain nothing
else.

| File | SHA-256 |
|------|---------|
| `freezefix/bin/freezefix.dll` | `d8a76f093170298056f8a7468fe82e9f1597b4b9a927119addad8e83db874f9c` |
| `freezemon/bin/freezemon.exe` | `cb11bc920925611b03b4c683713aaa6eb3c2b66661685fda1bdfed06a849e193` |

Toolchain used for the published binaries:

- Rust **1.99.0** (`x86_64-pc-windows-msvc`, LLVM 23.1.1), pinned by `rust-toolchain.toml`; rustup installs it
  automatically.
- Visual Studio 2022 Build Tools, MSVC toolset **14.44.35207** (`link.exe` 14.44.35229.0), Windows SDK.
- Dependencies pinned by each `Cargo.lock` (`windows-sys` 0.61.2, `serde_json` 1.0.151, `sha2` 0.10.9).

Build one crate in PowerShell (shown for `freezefix`; for `freezemon` use its folder and `freezemon.exe`):

```powershell
git clone <this repository>
cd <repository>\freezefix
Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$env:CARGO_ENCODED_RUSTFLAGS = @(
    "--remap-path-prefix=$((Get-Location).Path)=."
    "--remap-path-prefix=$cargoHome=~/.cargo"
    "-Clink-arg=/Brepro"
) -join [char]0x1f
$env:CARGO_INCREMENTAL = "0"
cargo build --release --locked
Get-FileHash target\release\freezefix.dll, bin\freezefix.dll
```

Both hashes must be equal to the value in the table above.

What these settings do:

- `--remap-path-prefix` replaces the absolute paths of the crate and of the cargo registry (which would otherwise
  appear in panic messages, including your user name) with `.` and `~/.cargo`. `CARGO_ENCODED_RUSTFLAGS` is used
  instead of `RUSTFLAGS` so that paths with spaces stay intact.
- `/Brepro` makes the MSVC linker write a content hash instead of the build time into the PE timestamp and the
  debug directory.
- `.gitattributes` forces LF line endings: `bodies.json` is embedded into the DLL and line numbers end up in panic
  locations, so a CRLF checkout would change the binary.
- Release profile: `lto = "fat"`, `codegen-units = 1`; `CARGO_INCREMENTAL=0`; `cargo build --locked`.

Checked: building from a different directory (with a space in its path) and with a different `CARGO_HOME` gives
identical files. Not guaranteed: a different MSVC linker version can produce a different file (the linker version
is written into the PE header, and layout may change). If the hashes differ, check your `link.exe` version first.

## CI

`.github/workflows/ci.yml` runs on `windows-latest` for both crates: `cargo fmt --check`,
`cargo clippy --all-targets -- -D warnings`, `cargo build --release --locked` and `cargo test`.

## Fullscreen stutter after extended play

If you get bursts of hitches about once a second during fullscreen play, try **Disable fullscreen
optimizations** as described in step 3 of [Quick start](#quick-start). This Windows setting addresses a
presentation issue separate from the integrity-check stalls handled by freezefix.

On the tested Windows 11 setup, Dark Souls III could run smoothly in Full Screen for about 14–29 minutes before
developing bursts of single-refresh hitches roughly every **1.051 seconds**. The ETW captures with those bursts
showed the game using independent flip in Full Screen. In this path, the Windows graphics scheduler
(`dxgmms2.sys`) skips updating a per-device Present statistic when an independent flip completes. A later
Desktop Window Manager (DWM) query checks that old frame number and timestamp against the current VSync model.
Once the timing error exceeds half the nominal refresh period, Windows resets its VSync estimate. Repeated
resets keep the target flip interval at 16.9491 ms while the display continues refreshing every 16.6802 ms.
That difference accumulates until a flip is scheduled past the next refresh boundary. In a steady burst,
62 flips then take 63 refreshes, producing the 1.051-second rhythm. Switching to the desktop and back cleared
the burst in a trace. Disabling Fullscreen Optimizations kept the game in Full Screen and switched it to a
different direct flip path. That trace showed no repeated resets and a target interval matching the display.

## Disclaimer

These are unofficial third-party tools, not affiliated with or endorsed by FromSoftware or Bandai Namco
Entertainment. DARK SOULS is a trademark or registered trademark of Bandai Namco Entertainment Inc.

## License

[MIT](LICENSE)
