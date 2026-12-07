## OrganCraft 0.3.0 (2026-12-07)

Partitioned FFT IR convolution reverb, progressive Crescendo pedal, ODF `[SwitchNNN]` + round-robin
attacks, `OrganCraft.clap` native egui editor window + NSIS bundling, expanded *Gespraech mit Bach*
with biography skill and 10 playable Brandenburg/Bach melodies, and DesignCraft Owner's Manual
booklet. 100 commands, 0 clippy warnings, `stdout-pure` MCP stdio.

**Highlights**

- **Gespraech mit Bach (Biography & Live Melodies)**: Bundled `organcraft-bach-life-and-works`
  skill (Eisenach through Leipzig, family, Silbermann/Trost organ tests, Potsdam 1747, Brandenburg
  Concertos 1-6) and offline Format 1 SMF melody synthesizer (`melody.list`, `melody.play`) with 10
  curated themes (`brandenburg_2`..`5`, `air_bwv1068`, `jesu_joy`, `wachet_auf`, `wtc_c_major`,
  `bach_motif`, `toccata_565`) wired into `TALK_TOOLS` / `PLAY_EXTRA_TOOLS`. Plus SpeechCraft
  heartbeat, keyboard focus, screen-reader live regions, and lost-context notice.
- **CLAP 1.2.2 Native Editor & NSIS Bundling**: Windows `egui-baseview` CLAP GUI editor window for
  `OrganCraft.clap` with lock-free `rtrb` UI-to-audio messaging, plus automatic installation of
  `OrganCraft.clap` into `%LOCALAPPDATA%\Programs\Common\CLAP\` via the Windows NSIS installer.
- **Acoustic Realism & ODF Completeness**: Partitioned FFT stereo Impulse Response convolution
  reverb (`organ.ir_load`, `organ.ir_clear`), progressive Crescendo pedal (`combo.crescendo` +
  Console slider), ODF `[SwitchNNN]` logic (`switch.set`), and round-robin alternative pipe attacks
  (`PipeNNNAttackCount`).
- **Owner's Manual & Platform Hygiene**: DesignCraft A5 PDF + EPUB 3 Owner's Manual, UTF-8 BOM
  tolerance on `organcraft-mcp` stdio (fixes PowerShell 5.1 probe), `xtask` workspace lints, and
  portable `ORGANCRAFT_BACH_DEPOT` lookup.
