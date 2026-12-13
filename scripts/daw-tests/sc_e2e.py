"""OrganCraft end to end in SoundCraft (the Storytold DAW): start the SoundCraft app, put the
OrganCraft CLAP plug-in on an instrument track with the Pitea set, add the opening of Bach's
Toccata and Fugue in D minor (BWV 565) as a MIDI clip, draw Plenum, play it live until the
organ has sounded for a few seconds, bounce the mix to WAV, and check the WAV.

SoundCraft is driven through its own control channel (`soundcraft-cli app`, port 7979), the
way an assistant or a script drives it; the plug-in is followed through its control port.

    uv run --with numpy --with soundfile --with mido python sc_e2e.py

Needs: SoundCraft installed (SOUNDCRAFT_EXE, SOUNDCRAFT_CLI), OrganCraft.clap installed, the
set and the MIDI file as for e2e.py. Closes a running SoundCraft first (without saving). Plays
through the default audio device.

SoundCraft 0.21 sends CLAP notes on channel 1 only, so the whole piece plays on manual I (the
pedal part included); see DAW_TESTS.md.
"""
import base64, json, os, shutil, socket, subprocess, sys, time

import numpy as np
import soundfile as sf

from e2e import MIDI, ORGAN, SECONDS, notes_from_midi

CLI = os.environ.get("SOUNDCRAFT_CLI", r"C:\Program Files\SoundCraft\soundcraft-cli.exe")
APP = os.environ.get("SOUNDCRAFT_EXE", r"C:\Program Files\SoundCraft\soundcraft.exe")
OUT = os.path.join(os.environ.get("ORGANCRAFT_DAW_OUT", os.path.join(os.environ.get("TEMP", "."), "organcraft-daw-tests")), "sc_e2e")
PLUG = "clap:dev.sandraschi.organcraft"
CONTROL_PORT = 47124
SR = 48000
TPS = 1920  # SoundCraft: 960 ticks per quarter at 120 bpm
PLAY_AFTER_SOUND = 8.0
T0 = time.time()


def log(s):
    print(f"{time.time() - T0:6.1f} s  {s}", flush=True)


def sc(method, params=None, timeout=60):
    """One call on SoundCraft's control channel; returns the parsed reply (or an error dict)."""
    try:
        p = subprocess.run([CLI, "app", "--compact", method, json.dumps(params or {})],
                           capture_output=True, text=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return {"error": f"no reply in {timeout} s"}
    try:
        return json.loads(p.stdout)
    except ValueError:
        return {"error": (p.stdout + p.stderr).strip()[-400:]}


def plugin_health():
    try:
        with socket.create_connection(("127.0.0.1", CONTROL_PORT), timeout=1) as c:
            c.sendall(b'{"command": "craft.health"}\n')
            reply = json.loads(c.makefile().readline() or "{}")
            return reply.get("result", reply)
    except (OSError, ValueError):
        return None


def plugin_registration():
    """How many stops the plug-in has drawn (its control port), or None."""
    try:
        with socket.create_connection(("127.0.0.1", CONTROL_PORT), timeout=2) as c:
            c.sendall(b'{"command": "organ.console"}\n')
            reply = json.loads(c.makefile().readline() or "{}")
            stops = reply.get("result", {}).get("stops", [])
            return sum(1 for x in stops if x.get("on") or x.get("drawn"))
    except (OSError, ValueError, AttributeError):
        return None


def main():
    os.makedirs(OUT, exist_ok=True)
    wav = os.path.join(OUT, "sc_e2e_bwv565.wav")
    if os.path.exists(wav):
        os.remove(wav)
    notes = notes_from_midi(MIDI, SECONDS)
    log(f"{len(notes)} notes of BWV 565 in the first {SECONDS:.0f} s; organ {ORGAN}")

    # Only one driver at a time: two would both drive the same SoundCraft.
    subprocess.run(["taskkill", "/F", "/IM", "soundcraft.exe"], capture_output=True)
    time.sleep(1)
    # A fresh SoundCraft config folder per run: the user's preferences and autosaves are not
    # touched, and no "Recover Unsaved Work" from an earlier run comes up.
    config = os.path.join(OUT, "soundcraft-config")
    shutil.rmtree(config, ignore_errors=True)
    os.makedirs(config, exist_ok=True)
    env = dict(os.environ, ORGANCRAFT_ORGAN=ORGAN, ORGANCRAFT_CLAP_CONTROL=str(CONTROL_PORT),
               SOUNDCRAFT_CONFIG_DIR=config)
    # The control channel is off unless the app is started with --control PORT.
    app = subprocess.Popen([APP, "--control", "7979"], env=env)
    for _ in range(60):
        if "error" not in sc("transport.status", timeout=10):
            break
        time.sleep(1)
    else:
        log("SoundCraft's control channel did not answer")
        app.kill()
        return 1
    log("SoundCraft is up")

    checks = []
    def check(name, ok, detail):
        checks.append(ok)
        print(("PASS " if ok else "FAIL ") + name + ": " + detail, flush=True)

    r = sc("session.new", {"name": "OrganCraft BWV 565", "sample_rate": SR})
    log(f"session.new: {json.dumps(r)[:160]}")
    r = sc("track.new", {"kind": "instrument", "name": "OrganCraft - BWV 565", "instrument": PLUG})
    log(f"track.new: {json.dumps(r)[:200]}")
    check("plug-in inserted", "error" not in r and '"ok":false' not in json.dumps(r).replace(" ", ""), json.dumps(r)[:160])
    r = sc("midi.new_clip", {"track": 1, "start": 0, "length": int(SECONDS * SR)})
    log(f"midi.new_clip: {json.dumps(r)[:200]}")
    clip = 2
    for k in ("clip", "id", "clip_id"):
        v = r.get("result", r).get(k) if isinstance(r.get("result", r), dict) else None
        if isinstance(v, int):
            clip = v
    failed = 0
    for (start, length, ch, pitch, vel) in notes:
        a = sc("midi.note_add", {"clip": clip, "pitch": pitch, "start_ticks": int(start * TPS),
                                 "length_ticks": max(int(length * TPS), 1), "velocity": vel, "channel": ch})
        failed += "error" in a
    listed = sc("midi.notes", {"clip": clip}).get("notes", [])
    log(f"{len(notes) - failed} of {len(notes)} notes added to clip {clip}; SoundCraft lists {len(listed)}")
    check("notes added", failed == 0 and len(listed) == len(notes), f"{len(listed)} listed, {len(notes)} sent")
    # SoundCraft's parameter command covers inserts, not the instrument slot, so Plenum is set
    # through the plug-in's state (Registration step 1), the way SoundCraft stores it anyway.
    state = {"organ_path": ORGAN, "registration": 1}
    r = sc("mix.insert_state", {"track": 1, "slot": "instrument",
                                "state": base64.b64encode(json.dumps(state).encode()).decode()})
    log(f"plug-in state with Registration = 1 (Plenum): {json.dumps(r)[:160]}")

    # Play live until the organ has sounded for a while (the set may still be decoding).
    r = sc("transport.play")
    log(f"transport.play: {json.dumps(r)[:120]}")
    t_play, first, peak_voices, loaded_at = time.time(), None, 0, None
    while time.time() - t_play < 150:
        h = plugin_health() or {}
        if h.get("sampled_organ") and loaded_at is None:
            loaded_at = time.time()
            log("plug-in: set installed")
        v = h.get("voices") or 0
        peak_voices = max(peak_voices, v)
        if v and first is None:
            first = time.time()
            log(f"first voices on the plug-in after {first - t_play:.1f} s of playback")
        if first and time.time() - first >= PLAY_AFTER_SOUND:
            break
        st = sc("transport.status", timeout=20)
        if '"playing":false' in json.dumps(st).replace(" ", ""):
            sc("transport.rtz")
            sc("transport.play")
        time.sleep(0.5)
    sc("transport.stop")
    log(f"stopped; up to {peak_voices} voices")
    check("set loaded in the plug-in", loaded_at is not None, "craft.health sampled_organ" if loaded_at else "never")
    check("played live", first is not None, f"{peak_voices} voices at most" if first else "no voices during playback")
    regs = plugin_registration()
    check("Plenum drawn", regs is not None and regs >= 1, f"{regs} stops drawn" if regs is not None else "no answer")

    # start and end are in samples.
    r = sc("file.bounce_mix", {"path": wav, "format": "wav", "start": 0, "end": int(SECONDS * SR)}, timeout=300)
    log(f"file.bounce_mix: {json.dumps(r)[:200]}")
    if not os.path.exists(wav):
        check("bounced", False, "no WAV")
    else:
        d, sr = sf.read(wav, always_2d=True)
        dur = len(d) / sr
        peak = float(np.max(np.abs(d))) if len(d) else 0.0
        check("bounced", abs(dur - SECONDS) < 0.5, f"{dur:.2f} s, {sr} Hz, {d.shape[1]} channels")
        check("finite", bool(np.isfinite(d).all()), "no NaN or inf")
        check("no clip", peak < 0.999, f"peak {20 * np.log10(max(peak, 1e-12)):.1f} dBFS")
        quiet = [a for a in range(0, int(SECONDS) - 4, 5)
                 if np.sqrt(np.mean(d[a * sr:(a + 5) * sr] ** 2)) < 10 ** (-50 / 20)]
        check("sounds throughout", not quiet, "every 5 s window above -50 dBFS" if not quiet else f"silent from {quiet} s")
    shot = os.path.join(OUT, "soundcraft.png")
    r = sc("ui.screenshot", {"path": shot})
    log(f"ui.screenshot: {json.dumps(r)[:160]}")
    app.kill()
    print(f"{sum(checks)} of {len(checks)} checks passed; files in {OUT}", flush=True)
    return 0 if all(checks) else 1


if __name__ == "__main__":
    sys.exit(main())