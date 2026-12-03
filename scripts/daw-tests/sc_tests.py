"""Systematic tests of OrganCraft.clap hosted by SoundCraft (soundcraft-cli, no window).

Each case builds a fresh session: instrument track(s) with the CLAP plug-in, a MIDI clip with
notes, optionally a stored plug-in state, then bounces the mix to WAV and measures it.
"""
import base64, json, os, subprocess, sys
import numpy as np
import soundfile as sf

import tempfile

CLI = os.environ.get("SOUNDCRAFT_CLI", r"C:\Program Files\SoundCraft\soundcraft-cli.exe")
BASE = os.environ.get("ORGANCRAFT_DAW_OUT", os.path.join(tempfile.gettempdir(), "organcraft-daw-tests"))
OUT = os.path.join(BASE, "sc")
os.makedirs(OUT, exist_ok=True)
SR = 48000
TPS = 1920  # ticks per second: SoundCraft counts 960 per quarter, 120 bpm
PLUG = "clap:dev.sandraschi.organcraft"
HOME = os.path.expanduser("~")
# Two free sets by Lars Palo; override with ORGANCRAFT_TEST_BUREA / ORGANCRAFT_TEST_PITEA.
BUREA = os.environ.get("ORGANCRAFT_TEST_BUREA", os.path.join(HOME, r"GrandOrgue\organs\Burea_Funeral_Chapel\burea_gravkapell.organ"))
PITEA = os.environ.get("ORGANCRAFT_TEST_PITEA", os.path.join(HOME, r"GrandOrgue\packages\PiteaMHS20250727.orgue") + "::PiteaExtended.organ")


def run_session(name, notes, seconds=6.0, state=None, env_organ=None, tracks=1):
    lines = []
    for t in range(tracks):
        lines.append("track.new " + json.dumps({"kind": "instrument", "name": f"Organ{t+1}", "instrument": PLUG}))
    # tracks get ids 1.., clips follow
    for t in range(tracks):
        lines.append("midi.new_clip " + json.dumps({"track": t + 1, "start": 0, "length": int(seconds * SR)}))
    for (tr, pitch, start_s, len_s, ch) in notes:
        clip = tracks + 1 + tr
        lines.append("midi.note_add " + json.dumps({"clip": clip, "pitch": pitch, "start_ticks": int(start_s * TPS), "length_ticks": int(len_s * TPS), "velocity": 100, "channel": ch}))
    if state is not None:
        for t in range(tracks):
            blob = base64.b64encode(json.dumps(state).encode()).decode()
            lines.append("mix.insert_state " + json.dumps({"track": t + 1, "slot": "instrument", "state": blob}))
    script = os.path.join(OUT, name + ".txt")
    with open(script, "w", newline="\n") as f:
        f.write("\n".join(lines) + "\n")
    wav = os.path.join(OUT, name + ".wav")
    if os.path.exists(wav):
        os.remove(wav)
    env = dict(os.environ)
    env.pop("ORGANCRAFT_ORGAN", None)
    if env_organ:
        env["ORGANCRAFT_ORGAN"] = env_organ
    p = subprocess.run([CLI, "script", script, "--bounce", wav, "--start", "0", "--end", str(seconds),
                        "--save", os.path.join(OUT, name + ".scraft")],
                       capture_output=True, text=True, env=env, timeout=600)
    if p.returncode != 0 or not os.path.exists(wav):
        return {"error": (p.stdout + p.stderr)[-800:]}
    data, sr = sf.read(wav, always_2d=True)
    return {"data": data, "sr": sr, "log": (p.stderr or "")[-300:]}


def db(x):
    return 20 * np.log10(max(float(x), 1e-12))


def rms(data, sr, a, b):
    seg = data[int(a * sr):int(b * sr)]
    return float(np.sqrt(np.mean(seg ** 2))) if len(seg) else 0.0


def peak_freq(data, sr, a, b, lo=20, hi=5000):
    seg = data[int(a * sr):int(b * sr)].mean(axis=1)
    seg = seg * np.hanning(len(seg))
    spec = np.abs(np.fft.rfft(seg))
    freqs = np.fft.rfftfreq(len(seg), 1 / sr)
    m = (freqs >= lo) & (freqs <= hi)
    return float(freqs[m][np.argmax(spec[m])])


def has_freq(data, sr, a, b, f, tol=3.0):
    """Energy near f stands at least 20 dB above the median of the band 20 Hz..5 kHz."""
    seg = data[int(a * sr):int(b * sr)].mean(axis=1)
    seg = seg * np.hanning(len(seg))
    spec = np.abs(np.fft.rfft(seg))
    freqs = np.fft.rfftfreq(len(seg), 1 / sr)
    near = spec[(freqs > f - tol) & (freqs < f + tol)].max()
    band = np.median(spec[(freqs > 20) & (freqs < 5000)])
    return db(near) - db(band)


results = []


def check(case, cond, detail):
    results.append((case, bool(cond), detail))
    print(("PASS " if cond else "FAIL ") + case + ": " + detail, flush=True)


def basic(r, case):
    if "error" in r:
        check(case, False, "host error: " + r["error"].replace("\n", " "))
        return False
    d = r["data"]
    check(case + " finite", np.isfinite(d).all(), "no NaN or inf")
    check(case + " no clip", np.abs(d).max() < 1.0, f"peak {db(np.abs(d).max()):.1f} dBFS")
    return True


def main(which):
    if "tonewheel" in which:
        c = "SC1 tonewheel A4"
        r = run_session("sc1", [(0, 69, 1.0, 2.0, 0)])
        if basic(r, c):
            d, sr = r["data"], r["sr"]
            check(c + " silent before", db(rms(d, sr, 0.05, 0.9)) < -90, f"{db(rms(d, sr, 0.05, 0.9)):.1f} dBFS")
            check(c + " sounds", db(rms(d, sr, 1.2, 2.8)) > -40, f"{db(rms(d, sr, 1.2, 2.8)):.1f} dBFS")
            check(c + " 440 Hz present", has_freq(d, sr, 1.2, 2.8, 440.0) > 20, f"{has_freq(d, sr, 1.2, 2.8, 440.0):.1f} dB over band median")
            check(c + " stops after release", db(rms(d, sr, 3.5, 5.8)) < -60, f"{db(rms(d, sr, 3.5, 5.8)):.1f} dBFS")
            check(c + " stereo", float(np.abs(d[:, 0] - d[:, 1]).max()) > 1e-4, "left and right differ (rotary)")
            base = rms(d, sr, 1.2, 2.8)
        c = "SC2 state: master_volume 0.2"
        r = run_session("sc2", [(0, 69, 1.0, 2.0, 0)], state={"master_volume": 0.2})
        if basic(r, c):
            ratio = db(rms(r["data"], r["sr"], 1.2, 2.8)) - db(base)
            exp = db(0.2 / 0.85)
            check(c, abs(ratio - exp) < 1.5, f"level change {ratio:.1f} dB, expected {exp:.1f} dB")
        c = "SC3 state: all drawbars in"
        r = run_session("sc3", [(0, 69, 1.0, 2.0, 0)], state={"drawbars": [0] * 9})
        if basic(r, c):
            v = db(rms(r["data"], r["sr"], 1.2, 2.8))
            check(c, v < -80, f"{v:.1f} dBFS with every drawbar at 0")
        c = "SC4 chord of 10 notes"
        r = run_session("sc4", [(0, n, 1.0, 2.0, 0) for n in (48, 52, 55, 60, 64, 67, 72, 76, 79, 84)])
        if basic(r, c):
            check(c + " sounds", db(rms(r["data"], r["sr"], 1.2, 2.8)) > -40, f"{db(rms(r['data'], r['sr'], 1.2, 2.8)):.1f} dBFS")
        c = "SC5 fast repeated notes end silent"
        r = run_session("sc5", [(0, 60 + (i % 5), 0.5 + i * 0.1, 0.08, 0) for i in range(30)], seconds=6.0)
        if basic(r, c):
            v = db(rms(r["data"], r["sr"], 4.5, 5.9))
            check(c, v < -60, f"{v:.1f} dBFS after the last note-off")
        c = "SC6 two instances"
        r = run_session("sc6", [(0, 60, 1.0, 2.0, 0), (1, 67, 1.0, 2.0, 0)], tracks=2)
        if basic(r, c):
            d, sr = r["data"], r["sr"]
            check(c, has_freq(d, sr, 1.2, 2.8, 261.63) > 20 and has_freq(d, sr, 1.2, 2.8, 392.0) > 20,
                  f"C4 {has_freq(d, sr, 1.2, 2.8, 261.63):.1f} dB, G4 {has_freq(d, sr, 1.2, 2.8, 392.0):.1f} dB")
    if "burea" in which:
        c = "SC7 Burea from ORGANCRAFT_ORGAN, manual"
        r = run_session("sc7", [(0, 60, 1.0, 2.0, 0)], env_organ=BUREA, seconds=6.0)
        if basic(r, c):
            d, sr = r["data"], r["sr"]
            check(c + " sounds", db(rms(d, sr, 1.3, 2.8)) > -50, f"{db(rms(d, sr, 1.3, 2.8)):.1f} dBFS")
            check(c + " release tail", db(rms(d, sr, 3.05, 3.3)) > -75, f"{db(rms(d, sr, 3.05, 3.3)):.1f} dBFS just after release")
            check(c + " ends", db(rms(d, sr, 5.0, 5.9)) < -70, f"{db(rms(d, sr, 5.0, 5.9)):.1f} dBFS")
            check(c + " pitch C4", has_freq(d, sr, 1.3, 2.8, 261.63, tol=4) > 15, f"{has_freq(d, sr, 1.3, 2.8, 261.63, tol=4):.1f} dB")
        # SoundCraft 0.21 sends every CLAP note on channel 0 (clap-host events.rs), so the
        # channel plan (manuals 1-3, pedal on 4) cannot be tested here; REAPER tests it.
        c = "SC8 host sends channel 0 only (manual plays note 36, not the pedal)"
        r = run_session("sc8", [(0, 36, 1.0, 2.0, 3)], env_organ=BUREA)
        if basic(r, c):
            f = peak_freq(r["data"], r["sr"], 1.3, 2.8)
            check(c, abs(f - 65.4) < 3, f"peak {f:.1f} Hz: Salicional C2 on the manual (Subbas would be 32.7 Hz)")
        c = "SC10 Burea from saved state, Gedackt bass half (stop 3, note 48)"
        r = run_session("sc10", [(0, 48, 1.0, 2.0, 0)], state={"organ_path": BUREA, "active_stops": [3]})
        if basic(r, c):
            v = db(rms(r["data"], r["sr"], 1.3, 2.8))
            check(c, v > -50, f"{v:.1f} dBFS")
        c = "SC11 Burea state master_volume 0.25"
        r = run_session("sc11", [(0, 48, 1.0, 2.0, 0)], state={"organ_path": BUREA, "active_stops": [3], "master_volume": 0.25})
        r10 = run_session("sc10b", [(0, 48, 1.0, 2.0, 0)], state={"organ_path": BUREA, "active_stops": [3]})
        if basic(r, c) and "error" not in r10:
            ratio = db(rms(r["data"], r["sr"], 1.3, 2.8)) - db(rms(r10["data"], r10["sr"], 1.3, 2.8))
            check(c, abs(ratio - db(0.25 / 0.85)) < 1.5, f"{ratio:.1f} dB, expected {db(0.25 / 0.85):.1f} dB")
    if "pitea" in which:
        c = "SC12 Pitea package spec from saved state"
        r = run_session("sc12", [(0, 60, 1.0, 2.0, 0)], state={"organ_path": PITEA}, seconds=5.0)
        tw = run_session("sc12tw", [(0, 60, 1.0, 2.0, 0)], seconds=5.0)
        if basic(r, c) and "error" not in tw:
            v = db(rms(r["data"], r["sr"], 1.3, 2.8))
            same = np.allclose(r["data"], tw["data"], atol=1e-6)
            check(c + " sounds", v > -60, f"{v:.1f} dBFS")
            check(c + " is the organ, not the tonewheel fallback", not same, "differs from the tonewheel render" if not same else "identical to the tonewheel render: the set was not loaded")
    if "pitea" in which:
        c = "SC13 Pitea Foundations, four-note chord plus pedal note"
        r = run_session("sc13", [(0, n, 1.0, 2.0, 0) for n in (48, 55, 60, 64)] + [(0, 36, 1.0, 2.0, 3)],
                        state={"organ_path": PITEA}, seconds=5.0)
        if basic(r, c):
            v = db(rms(r["data"], r["sr"], 1.3, 2.8))
            check(c + " sounds", v > -50, f"{v:.1f} dBFS")
    if "roundtrip" in which:
        c = "SC14 saved session reopens with the plug-in state"
        ref = os.path.join(OUT, "sc10.wav")
        sess = os.path.join(OUT, "sc10.scraft")
        wav = os.path.join(OUT, "sc14.wav")
        if os.path.exists(wav):
            os.remove(wav)
        empty = os.path.join(OUT, "empty.txt")
        with open(empty, "w") as f:
            f.write("# nothing\n")
        env = dict(os.environ)
        env.pop("ORGANCRAFT_ORGAN", None)
        p = subprocess.run([CLI, "script", empty, "--in", sess, "--bounce", wav, "--start", "0", "--end", "6"],
                           capture_output=True, text=True, env=env, timeout=600)
        if not os.path.exists(wav) or not os.path.exists(ref):
            check(c, False, (p.stdout + p.stderr)[-300:])
        else:
            a, _ = sf.read(ref, always_2d=True)
            b, _ = sf.read(wav, always_2d=True)
            n = min(len(a), len(b))
            diff = float(np.abs(a[:n] - b[:n]).max())
            check(c, diff < 1e-4, f"largest sample difference to the first bounce {diff:.2e}")
    fails = [x for x in results if not x[1]]
    print(f"\n{len(results) - len(fails)} of {len(results)} checks passed")
    with open(os.path.join(OUT, "results.json"), "w") as f:
        json.dump([{"check": a, "pass": b, "detail": c} for a, b, c in results], f, indent=1)


if __name__ == "__main__":
    main(sys.argv[1:] or ["tonewheel", "burea", "pitea", "roundtrip"])
