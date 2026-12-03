# Security

OrganCraft runs on your own computer. It opens network connections only when you ask it to (Mutopia
downloads, the LLM provider you chose, the local voice services), and its control port listens
on 127.0.0.1 only, when you open it.

## What to report

- Anything that lets a sample set, MIDI file, organ package or web page run code, read or write
  files outside what you opened, or crash the program in a way you can trigger on purpose.
- API keys leaking: OrganCraft keeps cloud LLM keys in Windows Credential Manager and should never
  print, log or send them anywhere but their provider.
- The control port or MCP server accepting commands it should refuse.

## How to report

Do not open a public issue with the details. Use GitHub's private vulnerability reporting for this
repository (Security > Report a vulnerability) when it is available, or open an issue that only
asks the maintainer for a private contact, without details.

Please include the OrganCraft version, Windows version and steps to reproduce. There is one
maintainer and no bounty; you will get an answer and credit in the changelog if you want it.

## Supported versions

Only the latest release and `main` receive fixes.
