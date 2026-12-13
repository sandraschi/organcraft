"""OrganCraft end to end in REAPER: start REAPER, get past its evaluation reminder, put the
OrganCraft CLAP plug-in on a track with the opening of Bach's Toccata and Fugue in D minor
(BWV 565), play it live for a few seconds, render it to WAV, and check the WAV.

The REAPER side is reaper_e2e.lua (a ReaScript). This driver prepares the notes, runs REAPER,
clicks "Still Evaluating" if the reminder shows (see rp_tests.py), and measures the render.

    uv run --with numpy --with soundfile --with mido --with pillow python e2e.py

Needs: REAPER (REAPER_EXE), OrganCraft.clap installed, a set (ORGANCRAFT_E2E_ORGAN, default the
Pitea starter organ), the MIDI file (ORGANCRAFT_E2E_MIDI, default the app's BWV 565 download).
Closes a running REAPER first (without saving). Plays through the default audio device.
"""
import os, subprocess, sys, tempfile, time

import json, socket, threading

import mido
import numpy as np
import soundfile as sf

from rp_tests import REAPER, dismiss_evaluation_reminder, grab_window

W = os.path.dirname(os.path.abspath(__file__))
HOME = os.path.expanduser("~")
OUT = os.path.join(os.environ.get("ORGANCRAFT_DAW_OUT", os.path.join(tempfile.gettempdir(), "organcraft-daw-tests")), "e2e")
ORGAN = os.environ.get("ORGANCRAFT_E2E_ORGAN", os.path.join(HOME, "GrandOrgue", "packages", "PiteaMHS20250727.orgue") + "::PiteaExtended.organ")
MIDI = os.environ.get("ORGANCRAFT_E2E_MIDI", os.path.join(os.environ.get("LOCALAPPDATA", HOME), "organcraft", "midi", "1_Toccata_and_Fugue_in_D_Minor.mid"))
SECONDS = float(os.environ.get("ORGANCRAFT_E2E_SECONDS", "30"))
# The Mutopia file has the right hand on channel 1, the left hand on 2 and the pedal on 3;
# OrganCraft plays manual I, II, III on channels 1 to 3 and the pedal on 4.
CHANNEL_MAP = {0: 0, 1: 1, 2: 3}


def notes_from_midi(path, seconds):
    """(start s, length s, channel, pitch, velocity) for notes starting before `seconds`.
    Program changes are left out: on OrganCraft they recall registrations."""
    mid = mido.MidiFile(path)
    t, held, out = 0.0, {}, []
    # Iterating a MidiFile yields messages with `time` in seconds, from the file's tempo map.
    for msg in mid:
        t += msg.time
        if msg.type not in ("note_on", "note_off"):
            continue
        key = (msg.channel, msg.note)
        if msg.type == "note_on" and msg.velocity > 0:
            held[key] = (t, msg.velocity)
        elif key in held:
            start, vel = held.pop(key)
            if start < seconds:
                out.append((start, max(min(t, seconds) - start, 0.02), CHANNEL_MAP.get(msg.channel, msg.channel), msg.note, vel))
    return sorted(out)


def lua_notes(notes, length):
    rows = ",\n".join("  {%.4f, %.4f, %d, %d, %d}" % n for n in notes)
    return "return {len = %.1f, notes = {\n%s\n}}\n" % (length, rows)


def close_reaper():
    if subprocess.run(["tasklist", "/FI", "IMAGENAME eq reaper.exe"], capture_output=True, text=True).stdout.count("reaper.exe"):
        print("closing the running REAPER (no save)")
        subprocess.run(["taskkill", "/F", "/IM", "reaper.exe"], capture_output=True)
        time.sleep(2)


CONTROL_PORT = 47123


def watch_plugin(t0, stop, events, peak_voices):
    """Ask the plug-in's control port (opt-in, localhost) once a second whether its sample set
    is installed, and REAPER which windows it has open; print every change with its time."""
    import ctypes
    from ctypes import wintypes
    user32 = ctypes.windll.user32
    last_health, last_windows = None, None
    while not stop.is_set():
        health = "no answer"
        try:
            with socket.create_connection(("127.0.0.1", CONTROL_PORT), timeout=1) as c:
                c.sendall(b'{"command": "craft.health"}\n')
                reply = json.loads(c.makefile().readline() or "{}")
                r = reply.get("result", reply)
                health = "set installed" if r.get("sampled_organ") else "no set yet"
                voices = r.get("voices")
                if voices:
                    peak_voices[0] = max(peak_voices[0], voices)
        except (OSError, ValueError):
            pass
        if health != last_health:
            events.append((time.time() - t0, "plug-in: " + health))
            print(f"{time.time() - t0:6.1f} s  plug-in: {health}")
            last_health = health
        titles = []

        @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
        def each(h, _):
            pid = wintypes.DWORD()
            user32.GetWindowThreadProcessId(h, ctypes.byref(pid))
            if user32.IsWindowVisible(h):
                n = user32.GetWindowTextLengthW(h)
                b = ctypes.create_unicode_buffer(n + 1)
                user32.GetWindowTextW(h, b, n + 1)
                if "REAPER" in b.value or "Render" in b.value or "Save" in b.value or "About" in b.value:
                    titles.append(b.value[:60])
            return True

        user32.EnumWindows(each, 0)
        windows = " | ".join(sorted(titles))
        if windows != last_windows:
            print(f"{time.time() - t0:6.1f} s  windows: {windows}")
            last_windows = windows
        time.sleep(0.5)


def main():
    os.makedirs(OUT, exist_ok=True)
    for f in ("log.txt", "e2e_bwv565.wav"):
        p = os.path.join(OUT, f)
        if os.path.exists(p):
            os.remove(p)
    notes = notes_from_midi(MIDI, SECONDS)
    with open(os.path.join(OUT, "notes.lua"), "w", newline="\n") as f:
        f.write(lua_notes(notes, SECONDS))
    print(f"{len(notes)} notes of BWV 565 in the first {SECONDS:.0f} s; organ {ORGAN}")

    close_reaper()
    env = dict(os.environ, ORGANCRAFT_E2E_DIR=OUT + os.sep, ORGANCRAFT_ORGAN=ORGAN,
               ORGANCRAFT_CLAP_CONTROL=str(CONTROL_PORT))
    proc = subprocess.Popen([REAPER, "-nosplash", "-new", os.path.join(W, "reaper_e2e.lua")], env=env)
    logp = os.path.join(OUT, "log.txt")
    t0, reminder = time.time(), False
    stop, events, shots, peak_voices = threading.Event(), [], {}, [0]
    threading.Thread(target=watch_plugin, args=(t0, stop, events, peak_voices), daemon=True).start()
    while time.time() - t0 < 600:
        if not reminder and time.time() - t0 < 60 and dismiss_evaluation_reminder(proc.pid):
            reminder = True
            print(f"{time.time() - t0:5.1f} s: evaluation reminder shown, 'Still Evaluating' clicked")
        text = open(logp).read() if os.path.exists(logp) else ""
        # Photograph the editor while the set loads, and once the organ has sounded.
        for tag, ready in (("loading", "GUI|open" in text and time.time() - t0 > 15 and "FIRST_SOUND|" not in text),
                           ("playing", "FIRST_SOUND|" in text)):
            if ready and tag not in shots:
                out = os.path.join(OUT, f"editor_{tag}.png")
                shots[tag] = grab_window("CLAPi: OrganCraft", out) and out
                print(f"{time.time() - t0:6.1f} s  editor photographed ({tag}): {shots[tag]}")
        if "DONE" in text or proc.poll() is not None:
            break
        time.sleep(1)
    try:
        proc.wait(timeout=30)
    except subprocess.TimeoutExpired:
        proc.kill()
    stop.set()
    print(f"--- REAPER ({time.time() - t0:.0f} s)\n" + (open(logp).read() if os.path.exists(logp) else "(no log)"))

    checks = []
    def check(name, ok, detail):
        checks.append(ok)
        print(("PASS " if ok else "FAIL ") + name + ": " + detail)

    text = open(logp).read() if os.path.exists(logp) else ""
    check("plug-in found", "FX|" in text, "CLAPi: OrganCraft on the track" if "FX|" in text else "not inserted")
    after = text.split("REGISTRATION|after render|")[1].split("\n")[0] if "REGISTRATION|after render|" in text else "no registration line after the render"
    check("Plenum drawn", "lenum" in after, after)
    check("sounded live", "FIRST_SOUND|" in text, text.split("FIRST_SOUND|")[1].split("\n")[0] if "FIRST_SOUND|" in text else "no sound on the track meter")
    wav = os.path.join(OUT, "e2e_bwv565.wav")
    if not os.path.exists(wav):
        check("rendered", False, "no WAV")
    else:
        d, sr = sf.read(wav, always_2d=True)
        dur = len(d) / sr
        peak = float(np.max(np.abs(d))) if len(d) else 0.0
        check("rendered", abs(dur - SECONDS) < 0.5 and sr == 48000, f"{dur:.2f} s, {sr} Hz, {d.shape[1]} channels")
        check("finite", bool(np.isfinite(d).all()), "no NaN or inf")
        check("no clip", peak < 0.999, f"peak {20 * np.log10(max(peak, 1e-12)):.1f} dBFS")
        # The Toccata starts at once: every 5-second stretch of the render must sound.
        quiet = []
        for a in range(0, int(SECONDS) - 4, 5):
            seg = d[a * sr:(a + 5) * sr]
            r = float(np.sqrt(np.mean(seg ** 2)))
            if r < 10 ** (-50 / 20):
                quiet.append(a)
        check("sounds throughout", not quiet, "every 5 s window above -50 dBFS" if not quiet else f"silent from {quiet} s")
        first = next((i / sr for i in range(0, len(d), sr // 100) if np.abs(d[i:i + sr // 100]).max() > 0.01), None)
        check("starts at the first note", first is not None and first < 0.5, f"first sound at {first:.2f} s" if first is not None else "never")
    check("editor shown", bool(shots.get("loading")) and bool(shots.get("playing")),
          ", ".join(f"{k}: {os.path.basename(v) if v else 'none'}" for k, v in shots.items()) or "no screenshots")
    check("voices reported while playing", peak_voices[0] > 0, f"up to {peak_voices[0]} voices seen on the control port")
    print(f"{sum(checks)} of {len(checks)} checks passed; files in {OUT}")
    return 0 if all(checks) else 1


if __name__ == "__main__":
    sys.exit(main())