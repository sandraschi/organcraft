# Feature names

OrganCraft's own features carry descriptive names. A third-party product name appears in what
users see (labels, help, READMEs, release text) only where it states a fact the user needs: a
file format OrganCraft reads, a product it really talks to, or a word that is not the product.
Rule 10 of `AGENTS.md`; this page records each decision. Last checked 2026-12-13.

## Renamed

| Was | Now | Where |
|---|---|---|
| "B3 Tonewheel" (Console toggle), "Console B3 bar" | "Tonewheel organ", the tonewheel bar | Console, FEATURES |
| "Leslie Fast" (Console toggle) | "Rotary fast" | Console |
| "Hammond tonewheel + Doppler Leslie synth" (command descriptions) | "tonewheel organ voice and its rotary speaker" | `tonewheel.*` commands, CLI, MCP, palette |
| "B3 single-trigger harmonic percussion" | "single-trigger harmonic percussion" | `tonewheel.percussion`, code comments |
| "Theatre organ and Hammond" (Music page heading) | "Theatre organ and tonewheel organ" | Music page |

The CLAP plug-in's parameters were already descriptive ("Rotary Fast", "Drawbar 16'").

## Allowed, with the reason

| Name | Use | Why it stays |
|---|---|---|
| GrandOrgue | "GrandOrgue sample sets", `.organ` and `.orgue` | The open file format OrganCraft reads. Always a format statement, never a feature name. Clean room: no GrandOrgue code is used. |
| Hauptwerk (as a word) | division names in stop lists, ledger examples, the arranger's list of main-division names | German for the Great division, used by organ builders for centuries; not the product. |
| CLAP, VST3, MIDI, WAV, WavPack, SMF, MusicXML, SVG, MCP | formats and protocols | Interoperability. |
| REAPER, SoundCraft, Bitwig, clap-validator | `docs/CLAP_AND_VST3.md`, `docs/DAW_TESTS.md` | Hosts the plug-in was tested in or is meant for: a statement of compatibility. |
| SpeechCraft, speech-mcp | Settings, chat read-aloud | Products OrganCraft talks to. |
| Ollama, LM Studio, OpenAI, DeepSeek, OpenRouter, Anthropic, Gemini | LLM & AI page | Providers the user chooses and pays for; the app calls their APIs. |
| Mutopia | Music page | Where the bundled free scores come from (attribution). |
| Lars Palo, familjenpalo.se | Welcome, Library (starter organs) | The maker of the free starter sets: credit and licence. |
| Hammond, Wurlitzer, Leslie (in questions and history) | chat prompt suggestions, the theatre and tonewheel skill | The instruments users ask about. The skill explains them as history; OrganCraft's own voice is called the tonewheel organ. |

## Open, for review

- `docs/OTHER_ORGAN_APPS.md` compares OrganCraft with other organ programs by name. It is a
  factual guide for people choosing software, not a feature name. Kept for now; if a reviewer
  reads the standard as barring it, move it to the wiki rather than delete it.
- `docs/HARDWARE.md` names MIDI keyboards and pedalboards as examples, with prices. Hardware
  that sends MIDI is an interoperability statement; same handling as above if questioned.
