# Screenshots

Taken on Goliath with Lars Palo's free sets (Bureå Gravkapell and Piteå Extended), 2026-12-03,
in the light skin on 2026-12-13, and the welcome screen and music library on 2026-12-26. `scripts/screenshots.py` retakes them: it starts the window
with private settings and asks it, over its control port, to show each page and photograph
itself (`ui.page`, `ui.skin`, `ui.screenshot`).

Note: the PNG files under `crates/organcraft-app/tests/snapshots/` and
`crates/organcraft-clap/tests/snapshots/` are automated `egui_kittest` regression fixtures, not
README screenshots; README screenshots always come from `scripts/screenshots.py`.

**Welcome** (2026-12-26): what you can do at once, and what was found on the computer.

![Welcome screen in the light skin](screenshots/welcome-light.png)

![Welcome screen in the baroque skin](screenshots/welcome.png)

**Console in the light skin**, and **the first start** with no organ installed: the built-in
tonewheel organ with its drawbars and a keyboard to click.

![Console in the light skin](screenshots/console-light.png)

![First start: tonewheel organ and clickable keyboard](screenshots/first-start-light.png)

**Console**: drawknobs per division, the manual, and the pedal drawn as a radiating pedalboard;
keys light while BWV 565 plays.

![Console with keyboard and pedalboard](screenshots/console.png)

**Score (F9)**: the playing piece as sheet music on right hand, left hand and pedal staves; the
amber cursor follows the music and marks the notes sounding.

![Score page with the cursor in BWV 565](screenshots/score.png)

**Organ (F10)**: photographs, facts, stop list and history, all read from the sample set.

![Organ page for Piteå Extended](screenshots/organ.jpg)

*Organ photograph from the Piteå School of Music sample set by Lars Palo, Graham Goode and
Panos Ghekas, CC BY-SA 2.5 Sweden; this screenshot is under the same licence.*

**Music** (library with Play and Score on every piece) and **Demo** (famous pieces, each with a
registration):

![Music library](screenshots/music.png)

![Demo programme](screenshots/demo.png)
