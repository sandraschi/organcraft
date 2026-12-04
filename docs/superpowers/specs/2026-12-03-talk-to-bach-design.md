# Talk to Johann Sebastian: real-time voice conversation in OrganCraft

Status: design, awaiting Sandra's approval. Date: 2026-12-03.
Repos touched: `speechcraft` (generic Live voice sessions) and `organcraft` (the Bach experience).

## Intent

Sandra has always wanted to talk to Johann Sebastian Bach. OrganCraft already has him as a chat
persona (Kanzleistil German, deep male voice Algenib) and already reads his text aloud. This
feature turns that into a spoken conversation in real time: you speak, he answers in his voice
within about a second, and, if you let him, he sits down at the organ and plays while he explains.

It is an experience feature, not a productivity feature. Success is that it feels like sitting
next to him at the console: short gaps, natural interruptions, his voice, his manner, and the
organ answering when he says "lassen Sie mich es Ihnen zeigen".

## Goals

- Spoken, low-latency conversation with the Bach persona from inside the OrganCraft window.
- Two conversation modes, switchable during a session:
  - **Talk**: he can look (what is loaded, playing, in the library, registration presets) but
    changes nothing.
  - **Play**: he can also start pieces and demos, pull stops, apply registration presets, change
    tempo, pause and stop, after asking and hearing your spoken yes.
- Two audio modes, switchable during a session:
  - **Speaker mode**: the mic is closed while he speaks and while the organ sounds, so neither
    is heard as you interrupting; you interrupt by holding a talk key.
  - **Headphones mode**: the mic is always open; you can talk over him and over the music.
- Live transcript of both sides in the chat dock.
- The Live voice machinery lives in SpeechCraft and is generic: any craft app with a control
  port can start a voice session with its own persona and tool list.

## Non-goals

- Not other personas in this round (the plumbing allows them; only Bach gets the button and a
  tuned voice prompt now).
- No tools that delete, import, download in bulk, record, change LLM or speech settings, load
  another organ or touch sample sets. These are never offered over voice.
- No wake word, no always-on listening outside an open session.
- No local (offline) speech model; this is Gemini Live only.

## Anti-goals (failure even if it technically works)

- Bach that sounds like a modern assistant ("Sure! Here is...") or switches to English unasked.
- Long silences: if a tool call takes time he must say something first (4 Live's immediate
  acknowledgement does this; do not suppress it).
- The organ or his own voice coming back through the speakers and making him interrupt himself.
- A key in OrganCraft. OrganCraft must keep holding no Google key; SpeechCraft holds it.
- Unreadable UI: high contrast, no light grey on white, Ctrl+wheel zoom keeps working.

## Constraints and facts (verified 2026-12-03)

- Model `gemini-4-live` (preview). Voice `Algenib` works on it; a test question in German got
  his first audio after 0.93 s and a period-appropriate German answer.
- The Live API is served on `v1beta`; `v1` returns HTTP 404 on connect (found today in
  speech-mcp after google-genai 3.x switched its default). Any client must pin v1beta.
- Audio: input raw 16-bit PCM 16 kHz mono, about 100 ms chunks; output raw 16-bit PCM 24 kHz
  mono. Session limits: about 15 min audio per session, about 10 min per connection,
  resumption tokens valid about 2 h (use them to survive both limits transparently).
- `thinking_level` is opt-in on 4 Live; omit it for the fast default.
- Price about $0.023 per minute of active audio.
- SpeechCraft today: `speechcraft-mcp --serve` on 127.0.0.1:14132 (tiny_http), Gemini key in
  Windows Credential Manager (`--set-gemini-key`, fallback env), mic capture
  (`speechcraft-dsp/capture.rs`), playback (`player.rs`), tokio in the workspace.
- OrganCraft today: control port (`organcraft --control PORT`, 127.0.0.1 only), one JSON line
  per request `{"command", "params"}`, one per reply `{"ok", "result" | "error"}`; command
  catalog with a read-only flag; Bach persona style in `organcraft-core/src/chat.rs`;
  `speech.rs` calls SpeechCraft first.
- Fleet rules: LF line endings, no em dashes anywhere, one trunk, reusable protocols go to
  storytold/craft-libs, egui contrast and zoom rules.

## Approaches considered

1. **OrganCraft talks to Gemini Live directly** with the key it keeps for its Gemini chat
   provider. Fewest moving parts, works without other apps, but OrganCraft would hold audio
   and key handling for Live, and every other craft would have to repeat it.
2. **Through speech-mcp.** Live proxy already exists in Python; needs tool relaying; only works
   on machines running Sandra's fleet, so Storytold beta testers could not use it.
3. **Through SpeechCraft (chosen by Sandra).** SpeechCraft gains generic Live voice sessions:
   it owns mic, speaker, key and the Gemini connection; apps provide persona, voice, language
   and tools, and execute tool calls on their own control port. Biggest job of the three, but
   it gives every craft app real-time voice, keeps keys out of the apps, and fits the craft
   command bus standard.

## Design

### Roles

```
 Sandra's mic/speakers
        |
   SpeechCraft (serve, 14132) ---- WSS v1beta ---- Gemini Live (gemini-4-live)
        |   owns: audio in/out, key, session, resumption, gating
        |   tool call -> JSON line -> app control port -> reply -> tool response
        v
   OrganCraft window (control port, auto-opened for the session)
        owns: persona text, tool list per mode, mode switch, UI, transcript view
```

### SpeechCraft: Live voice sessions (generic)

HTTP on the existing serve port (exact shape is the builder's call; this is the proposal):

- `POST /api/v1/live/start` body:
  `{ app, system_instruction, voice, language?, model?, tools: [ {name, command, description, parameters} ],
     tool_port, allowed_tools, audio_mode: "speaker"|"headphones" }`
  returns `{ session_id }`. One session at a time; a second start is refused with the owner's
  app name.
- `POST /api/v1/live/stop`
- `POST /api/v1/live/update` `{ allowed_tools?, audio_mode?, note? }`: switch modes without
  dropping the conversation. `note` is a short text the model receives (for example "Modus:
  nur Gespraech, bitte nichts spielen"). Use 4 Live's mid-session instruction update if the
  API offers it, otherwise send it as a text turn.
- `POST /api/v1/live/talk` `{ down: true|false }`: the hold-to-talk key (speaker mode).
- `POST /api/v1/live/gate` `{ external_sound: true|false }`: the app says its own audio
  (organ) is sounding; in speaker mode this closes the mic.
- `GET /api/v1/live/events?since=N`: transcript pieces (`user`, `model`, partial and final),
  tool calls and their results, state changes (`listening`, `speaking`, `thinking`, `gated`),
  errors. Polling every 100 to 200 ms is enough for a transcript; the builder may choose SSE
  instead.

Session engine (tokio, in speechcraft-core or a new crate):

- WebSocket client to the Live endpoint, `v1beta`, key from Credential Manager, never logged.
- Mic: capture at device rate, resample to 16 kHz mono, send 100 ms chunks.
- Speaker: play 24 kHz output through the player; on server `interrupted`, flush playback.
- Gating in speaker mode: do not send mic audio while (a) the model is speaking or still
  playing out, plus a short tail (about 300 ms), or (b) the app reports external sound; the
  talk key overrides both and also flushes his playback (barge-in). Headphones mode: never
  gate.
- Tool calls: if the name is not in `allowed_tools`, answer the model with an error result
  ("In diesem Modus nicht erlaubt") without contacting the app. Otherwise send
  `{"command": <the entry's command>, "params": args}` as one line to 127.0.0.1:`tool_port`, wait for the reply
  line (timeout 30 s), return `result` or `error` as the tool response. Each tool entry carries
  `name` (what the model sees, built with `chat::tool_name`) and `command` (the catalog id sent
  to the control port), so SpeechCraft needs no knowledge of any app's naming. `allowed_tools`
  lists names.
- Resumption: keep the latest resumption handle; on connection end or session limit,
  reconnect with it so the conversation continues; tell the app via an event.
- Reusable pieces (Live protocol types, the WebSocket client) should be written so they can
  move to storytold/craft-libs.

### OrganCraft: the Bach experience

- Chat dock: a button "Mit Johann Sebastian sprechen" (and the English label in English UI),
  enabled when SpeechCraft answers on its port. While a session runs, the dock shows:
  the live transcript (his lines in the persona's styling), a state line (hoert zu, spricht,
  denkt, spielt), two switches **Gespraech / Am Spieltisch** and **Lautsprecher / Kopfhoerer**,
  a hold-to-talk control (key binding listed in `actions.rs` like every window action), the
  elapsed session time (cost runs at about $0.023 per active minute; no cap), and End.
- Starting a session: open the control port if it is closed (any free 127.0.0.1 port; close it
  again at the end if it was opened only for this), build the voice system prompt, send
  `live/start` with Algenib, the full voice tool list, `allowed_tools` for the chosen mode and
  the chosen audio mode.
- Voice system prompt: derived from the Bach persona in `chat.rs` plus a voice addendum
  (including the deep, calm bass delivery that `speech::voice_for` gives SpeechCraft as a style
  today, since Live has no separate style field):
  speak, do not write (no lists, no markup); short turns, two or three sentences unless asked
  for more; stay in early-eighteenth-century German even if addressed in English, unless asked
  to switch; in Am Spieltisch mode, ask before playing or changing anything and act only after
  a clear yes; say a word before a slow tool call; current state (organ, what is playing) as in
  the chat prompt.
- Tool lists (catalog ids):
  - Gespraech (read only): craft.status, organ.console, organ.info, player.status, midi.list,
    midi.info, demo.list, registration.presets, registration.preview, music.catalogue,
    organs.catalogue, temperament.table, organcraft.skill_list, organcraft.skill_read.
  - Am Spieltisch adds: demo.play, midi.play, player.stop, player.pause, player.tempo,
    registration.apply, stop.set, stop.set_all, coupler.set, tremulant.set, enclosure.set,
    key.play, engine.panic.
  - Never over voice: everything else (midi.import/update/delete, music.download and refresh,
    capture.*, sampleset.*, llm.*, speech.*, organ.load, organ.check, engine.gain, key.press and
    key.release, sample.inspect, odf.summary, package.organs, craft.health).
- Gating: when the player starts or stops (and on engine.panic), post `live/gate` so speaker
  mode closes the mic while the organ sounds.
- Speech module: while a Live session runs, `speech.say` must not speak over him (refuse or
  queue with a clear message).
- Transcript: write the spoken conversation to the existing transcript folder like chat
  transcripts, marked as voice.
- Catalog / CLI / MCP: add `voice.status`, `voice.start`, `voice.stop`, `voice.mode` commands so
  the feature follows the craft command bus standard (start from CLI for testing). These are
  not themselves offered to the model.

### Errors and edge cases

- SpeechCraft not running: the button is disabled with a tooltip saying how to start it.
- No key in SpeechCraft: show its message (key missing or rejected); OrganCraft never asks for
  the key itself.
- Organ not loaded in Am Spieltisch mode: tool replies already say so; he should offer to talk
  instead.
- Mic or speaker device missing or lost: session ends with a clear message.
- OrganCraft closes during a session: SpeechCraft notices the control port is gone on the next
  tool call or by a heartbeat and ends the session.

## Decided by Sandra

- Build this as Option 3, SpeechCraft as the home of Live voice.
- Both conversation modes, switchable.
- Both audio modes (speaker and headphones), switchable.

## Calls made by Claude (correct freely)

- Soft spoken consent in Am Spieltisch mode, safe because destructive commands are never
  offered over voice.
- Tool calls travel over OrganCraft's existing control port rather than a new channel.
- Polling for events; SSE allowed.
- Model gemini-4-live, voice Algenib, no thinking by default.
- German labels "Gespraech" and "Am Spieltisch" (with umlauts in the UI).

## Left to the builder

- The control port must accept the SpeechCraft connection alongside any `--connect` client
  (check `control.rs`; serialize command execution if it does not already).
- Crate layout in SpeechCraft, choice of WebSocket and resampling crates (search crates.io
  first, prefer existing crates).
- Exact HTTP shapes, event schema, gate tail length, talk key binding.
- Whether mid-session instruction updates exist in the API or the note goes as a text turn.
- Tests: protocol and tool relay against recorded Live JSON and an in-memory control port;
  gating logic as pure functions; one manual end-to-end run with Sandra.

## Amendment 2026-12-04 (final-review fix wave)

- `player.stop` and `engine.panic` moved from the Am Spieltisch additions into the Gespraech
  set: stopping only makes things quieter, so he may halt the organ in a plain conversation
  too, without asking. Gespraech now offers 16 tools, Am Spieltisch adds 11, 27 in total.
  Every Gespraech tool is read-only except these two (tested in `voice.rs`).
- `/api/v1/live/start` answers at once with 202 `{success, session_id, since}`; the session
  comes up afterwards (`session started` event with `session_id` and `input_device`, or
  `error` plus `session ended`). Clients poll events from `since` and ignore `session`
  events of other sessions. SpeechCraft ends a session (`app_gone`) when nobody polled
  events or status for 15 s.
