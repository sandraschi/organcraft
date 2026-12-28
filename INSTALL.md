# Installing OrganCraft

All official release packages and checksums (`SHA256SUMS.txt`) are published on
[GitHub Releases](https://github.com/sandraschi/organcraft/releases/latest).

## Windows (x64, tested platform)

### Recommended: per-user installer

1. Download `organcraft-<version>-setup.exe` from Releases.
2. Run it (no administrator rights required). Because the installer is unsigned, Windows
   SmartScreen may prompt: choose **More info** -> **Run anyway**.
3. The installer installs `organcraft.exe`, `organcraft-mcp.exe`, `OrganCraft.clap` (into
   `%LOCALAPPDATA%\Programs\Common\CLAP\`), a Start Menu entry, and an uninstaller.
4. Verify: launch **OrganCraft** from the Start Menu. Click a key on the built-in tonewheel
   keyboard to confirm audio, or click a free starter organ in the Welcome / Setup screen.

### Plain executables or portable zip

- Download `organcraft.exe` (desktop window), `organcraft-mcp.exe` (CLI / MCP server), and
  optionally `OrganCraft.clap` (copy to `%LOCALAPPDATA%\Programs\Common\CLAP\` for your DAW).
- A flat portable zip (`organcraft-<version>-windows-x64-portable.zip`) is also provided as an
  extra for launcher tools.

### Claude Desktop (`.mcpb` bundle)

1. Download `organcraft-v<version>.mcpb` from Releases and open it in Claude Desktop.
2. When prompted, select the two folders the agent is allowed to read from and write to
   (`--automation-read-root` and `--automation-write-root`).
3. Verify: ask Claude to call `craft_health`.

## Linux (x64, CLI tested in Ubuntu 22.04; desktop window untested)

- **AppImage**: download `organcraft-<version>-linux-x86_64.AppImage`, make it executable
  (`chmod +x`), and run it.
- **Archive**: download `organcraft-<version>-linux-x64.tar.gz` (`bin/organcraft`,
  `bin/organcraft-mcp`, `share/` desktop entry and icon).
- Verify CLI: `./organcraft-mcp commands --json | head -n 20`.

## macOS (Apple Silicon, untested on hardware)

- **Disk image**: download `organcraft-<version>-macos-arm64.dmg` and drag `OrganCraft.app` to
  Applications. Because it is unsigned, right-click -> **Open** on first launch.
- **Archive**: `organcraft-<version>-macos-arm64.tar.gz` (`bin/organcraft`, `bin/organcraft-mcp`).

## Sample sets

OrganCraft does not bundle commercial sample sets. After launch:
- Use **Help > Setup** or **Library (F3)** to install one of the free starter organs with one click.
- Or browse **Find Organs (F7)** for links to free GrandOrgue sample sets (`.organ` / `.orgue`).

## Verify checksums

Compare your downloaded file against `SHA256SUMS.txt`:

```powershell
Get-FileHash organcraft-0.6.0-setup.exe -Algorithm SHA256
```

See [docs/GETTING_STARTED.md](docs/GETTING_STARTED.md) for first-organ setup and MIDI tips.
