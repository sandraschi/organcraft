# OrganCraft Help

Skeleton (Tier 0). Full Help Center content is Planned.

## Get started

- `organcraft <file.organ>` opens a GrandOrgue-format organ definition and shows its console. Nothing makes sound yet.
- `organcraft-mcp odf <file.organ>`, `inspect <file.wav>`, `temperament <name>`, `presets` print JSON.

## Pitfalls and safety

- Only use sample sets you have the right to use. Record a real organ only with its owner's written consent.

## Driving OrganCraft from an agent or a script

Everything OrganCraft can do is a command with a dotted id and JSON parameters.
`organcraft-mcp commands` lists them, `organcraft-mcp describe <id>` shows one.

- Script: `organcraft-mcp run --cmd 'organ.load={"path":"C:\\organs\\x.organ"}' --cmd 'stop.set_all={"on":true}' --cmd 'key.play={"manual":0,"note":60}'`.
  Commands run in order in one session and stop at the first failure.
- MCP: add `organcraft-mcp.exe` with the argument `mcp` to your client. Each command is a tool,
  with the dot written as an underscore (`stop.set` is `stop_set`). The server plays through
  the default audio device itself; the app window does not need to be open.
- Watch it happen: start the window with `organcraft --control 14134`, and give the MCP client
  the arguments `mcp --connect 14134` instead. Stops move and keys light up on the console as
  the agent plays. The port only listens on this computer and only when you ask for it. If the
  window is not open, the server exits with a message saying so.

## Sampling a real organ

`capture.tiers` lists the three ways to press the keys: a person, a DIY plunger hat, or a robot
arm. Today only the person works: draw one stop on the organ, run
`organcraft-mcp capture --out principal8.wav --first 36 --last 96`, and press and release each
key when the terminal says so. You get the recording and a timing file beside it. Cutting the
recording into single pipes is not built yet. See `docs/CAPTURE.md`.
