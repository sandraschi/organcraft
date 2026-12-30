# OrganCraft v0.8.0

Changes since v0.7.0:

- **Starts on a fresh Windows.** 0.7.0 needed the Visual C++ runtime and refused to start without it. The programs and the plug-in now bring what they need. No black console window opens beside the app.
- **Security:** the Linux packages contain corrected versions of zbus and zvariant (RUSTSEC-2026-0740, RUSTSEC-2026-0741).
- **Voicing per stop:** loudness, tuning, position between left and right, and brightness, on the Organ page. Saved per organ, also used by Save as WAV.
- **Leave out stops** you do not need: they use no memory (Organ page).
- **Photo console:** play on the sample set's own picture of its console. Newer sets with `[PanelNNN]` entries show the drawn console only.
- **Wind supply** that sags and swings when many pipes speak, and a polyphony cap (Settings > Audio).
- **MIDI output:** lamps and motor drawknobs of a MIDI console can follow the stops. Not yet tried on a real console.
- **Several loudspeaker pairs**, one per windchest. Not yet tried on a device with more than two channels.
- **Fixed:** no window appeared when the MIDI service of Windows did not answer; choosing another sound device or buffer size no longer loses the organ; Settings > Audio no longer stutters; a crash on Windows when the command line or an agent used the sound device.

Polyphony, wind, loudspeaker routing and the MIDI output are not kept after closing OrganCraft.

## Install

Download the per-user `organcraft-0.8.0-setup.exe` (no admin rights, adds a
Start Menu entry, `OrganCraft.clap`, and an uninstaller) or the plain `.exe`
files below. Linux (`tar.gz`, `AppImage`) and macOS (`tar.gz`, `.dmg`) packages
are attached by CI after the tag push. `SHA256SUMS.txt` lists the checksums.
The exes are unsigned: Windows SmartScreen may ask, choose "More info" then
"Run anyway".
