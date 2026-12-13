# Privacy

OrganCraft has no account, no telemetry, no analytics and no update check. It sends nothing
anywhere unless you use one of the features below, and each of them says where it goes. This
page lists every place OrganCraft connects to. Checked against the code on 2026-12-14.

## Things that stay on your computer

- Your organs, MIDI files, recordings, sample-set ledgers, combinations and settings, in your
  user folders (`%LOCALAPPDATA%\organcraft` on Windows).
- The assistant's chat transcripts: one file per day, `chat\YYYY-MM-DD.jsonl` in the same
  folder. Delete them when you like.
- API keys for cloud models: in the operating system's credential store (Windows Credential
  Manager, under `organcraft-llm`), never in a settings file. `llm.json` records only which
  provider and model you chose.
- The control ports (`organcraft --control PORT`, and `ORGANCRAFT_CLAP_CONTROL` for the DAW
  plug-in): they listen on 127.0.0.1 only and are off unless you turn them on. While one is
  open, any program on this computer can play and change the organ.

## Downloads (what OrganCraft fetches, nothing is uploaded)

Plain HTTPS requests that send the address and a User-Agent naming OrganCraft and its GitHub
page:

- **Starter organs** (Welcome, Library, `organs.install_starter`): from Lars Palo's server,
  `familjenpalo.se`. Only the two listed sets can be fetched.
- **Music** (Music page, `music.refresh`, `music.download`, `demo.play` the first time): the
  Mutopia Project's catalogue and MIDI files, `www.mutopiaproject.org`.

## The assistant (chat, Ctrl+J, and `organcraft-mcp ask`)

You choose the model in LLM & AI (F8). What is sent, to that model only:

- the system prompt, which includes a short state text: the loaded organ's name, its number of
  stops and manuals and the stops drawn; while an organ loads, its file name; the piece playing and where; and the page the window shows;
- the conversation so far;
- the results of the tools the assistant calls, for example the stop list, the names of the
  pieces in your MIDI library or the organs installed on this computer. Some results carry file
  paths, which can contain your user name; read-only tools run without asking, so choose a local
  model if that matters to you.

Where it goes depends on the provider:

| Provider | Where |
|---|---|
| Ollama, LM Studio | Your own computer (127.0.0.1); nothing leaves it. |
| OpenAI | api.openai.com |
| DeepSeek | api.deepseek.com |
| OpenRouter | openrouter.ai, which forwards to the model you pick |
| Anthropic | api.anthropic.com |
| Google Gemini | generativelanguage.googleapis.com |

Each provider's own privacy terms apply to what it receives. Commands that send text to a model
are marked open-world in the command catalog (`llm.models`, `llm.test`) and over MCP.

## Reading aloud and talking with Johann Sebastian

OrganCraft never holds a Google key. Speech goes through a speech service on your own computer,
the fleet's SpeechCraft (127.0.0.1:14132) or speech-mcp (127.0.0.1:10909), if you run one:

- **Read aloud** (`speech.say`): the text of the reply goes to that service, which sends it to
  Google's Gemini text-to-speech and plays the audio.
- **Talking with Johann Sebastian** (`voice.start`): your microphone audio, his system prompt
  (with the same state text as the assistant's) and the results of his tool calls go through
  SpeechCraft to Google's Gemini live model. The microphone is open only while the conversation
  runs; `voice.stop` (or the button) ends it and releases microphone and speakers.

Both are marked open-world. Google's terms for the Gemini API apply to what it receives.

## The DAW plug-in

`OrganCraft.clap` connects to nothing. It reads the sample set you choose and stores its
settings in your DAW project.