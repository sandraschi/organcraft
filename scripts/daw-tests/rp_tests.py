"""Drive REAPER through reaper_tests.lua and measure the renders."""
import json, os, subprocess, sys, time
import numpy as np
import soundfile as sf

import tempfile

REAPER = os.environ.get("REAPER_EXE", r"C:\Program Files\REAPER (x64)\reaper.exe")
W = os.path.dirname(os.path.abspath(__file__))
BASE = os.environ.get("ORGANCRAFT_DAW_OUT", os.path.join(tempfile.gettempdir(), "organcraft-daw-tests"))
RP = os.path.join(BASE, "rp")
os.makedirs(RP, exist_ok=True)
HOME = os.path.expanduser("~")
BUREA = os.environ.get("ORGANCRAFT_TEST_BUREA", os.path.join(HOME, r"GrandOrgue\organs\Burea_Funeral_Chapel\burea_gravkapell.organ"))
PITEA = os.environ.get("ORGANCRAFT_TEST_PITEA", os.path.join(HOME, r"GrandOrgue\packages\PiteaMHS20250727.orgue") + "::PiteaExtended.organ")

A4 = [[1.0, 2.0, 0, 69, 100]]
RUNS = {
    "tonewheel": (None, [
        {"name": "ra1_a4_48k", "notes": A4},
        {"name": "ra2_a4_44k", "notes": A4, "sr": 44100},
        {"name": "ra3_a4_96k", "notes": A4, "sr": 96000},
        {"name": "ra4_master_02", "notes": A4, "params": [["Master Volume", 0.2]]},
        {"name": "ra5_env_master", "notes": [[1.0, 2.5, 0, 69, 100]],
         "envelopes": [["Master Volume", [[0.0, 0.85], [2.0, 0.85], [2.001, 0.2]]]]},
        {"name": "ra6_cc11", "notes": [[1.0, 2.5, 0, 69, 100]], "ccs": [[0.0, 0, 11, 127], [2.0, 0, 11, 32]]},
        {"name": "ra7_reopen_ra4", "reopen": "ra4_master_02"},
    ]),
    "burea": (BUREA, [
        {"name": "rb1_c4_ch1", "notes": [[1.0, 2.0, 0, 60, 100]]},
        {"name": "rb2_c2_ch4_pedal", "notes": [[1.0, 2.0, 3, 36, 100]]},
        {"name": "rb3_c4_ch2_none", "notes": [[1.0, 2.0, 1, 60, 100]]},
        {"name": "rb4_c4_44k", "notes": [[1.0, 2.0, 0, 60, 100]], "sr": 44100},
        {"name": "rb5_c4_96k", "notes": [[1.0, 2.0, 0, 60, 100]], "sr": 96000},
        {"name": "rb6_cc11", "notes": [[1.0, 2.5, 0, 60, 100]], "ccs": [[0.0, 0, 11, 127], [2.0, 0, 11, 32]]},
        {"name": "rb7_chord_pedal", "notes": [[1.0, 2.0, 0, n, 100] for n in (48, 52, 55, 60, 64, 67, 72)] + [[1.0, 2.0, 3, 36, 100]]},
    ]),
    "pitea": (PITEA, [
        {"name": "rc1_four_divisions", "len": 9,
         "notes": [[1.0, 1.5, 0, 60, 100], [3.0, 1.5, 1, 60, 100], [5.0, 1.5, 2, 60, 100], [7.0, 1.5, 3, 36, 100]]},
    ]),
}


def lua_value(v):
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, (int, float)):
        return repr(v)
    if isinstance(v, str):
        return json.dumps(v)
    if isinstance(v, list):
        return "{" + ", ".join(lua_value(x) for x in v) + "}"
    if isinstance(v, dict):
        return "{" + ", ".join(f"{k} = {lua_value(x)}" for k, x in v.items()) + "}"
    raise TypeError(v)


def run_reaper(label, organ, cases, timeout=600):
    with open(os.path.join(RP, "cases.lua"), "w", newline="\n") as f:
        f.write("return " + lua_value(cases) + "\n")
    logp = os.path.join(RP, "log.txt")
    if os.path.exists(logp):
        os.remove(logp)
    for c in cases:
        p = os.path.join(RP, c["name"] + ".wav")
        if os.path.exists(p):
            os.remove(p)
    env = dict(os.environ)
    env.pop("ORGANCRAFT_ORGAN", None)
    env["ORGANCRAFT_DAW_RP"] = RP + os.sep
    if organ:
        env["ORGANCRAFT_ORGAN"] = organ
    proc = subprocess.Popen([REAPER, "-nosplash", "-new", os.path.join(W, "reaper_tests.lua")], env=env)
    t0 = time.time()
    while time.time() - t0 < timeout:
        if os.path.exists(logp) and "DONE" in open(logp).read():
            break
        if proc.poll() is not None:
            break
        time.sleep(2)
    try:
        proc.wait(timeout=20)
    except subprocess.TimeoutExpired:
        proc.kill()
        subprocess.run(["taskkill", "/F", "/IM", "reaper.exe"], capture_output=True)
    log = open(logp).read() if os.path.exists(logp) else "(no log)"
    print(f"--- REAPER run {label}: {time.time() - t0:.0f} s\n{log}")
    return log


def db(x):
    return 20 * np.log10(max(float(x), 1e-12))


def load(name):
    p = os.path.join(RP, name + ".wav")
    if not os.path.exists(p):
        return None, None
    d, sr = sf.read(p, always_2d=True)
    return d, sr


def rms(d, sr, a, b):
    seg = d[int(a * sr):int(b * sr)]
    return float(np.sqrt(np.mean(seg ** 2))) if len(seg) else 0.0


def spectrum(d, sr, a, b):
    seg = d[int(a * sr):int(b * sr)].mean(axis=1)
    seg = seg * np.hanning(len(seg))
    return np.fft.rfftfreq(len(seg), 1 / sr), np.abs(np.fft.rfft(seg))


def fundamental_near(d, sr, a, b, f, tol):
    """Frequency of the strongest bin within f +- tol, and its level over the band median."""
    fr, sp = spectrum(d, sr, a, b)
    m = (fr > f - tol) & (fr < f + tol)
    i = np.argmax(sp[m])
    band = np.median(sp[(fr > 20) & (fr < 5000)])
    return float(fr[m][i]), db(sp[m][i]) - db(band)


results = []


def check(case, cond, detail):
    results.append({"check": case, "pass": bool(cond), "detail": detail})
    print(("PASS " if cond else "FAIL ") + case + ": " + detail, flush=True)


def basic(name):
    d, sr = load(name)
    if d is None:
        check(name, False, "no render")
        return None, None
    check(name + " finite", np.isfinite(d).all(), "no NaN or inf")
    check(name + " no clip", np.abs(d).max() < 1.0, f"peak {db(np.abs(d).max()):.1f} dBFS, {sr} Hz")
    return d, sr


def analyse(label):
    if label == "tonewheel":
        ref = None
        for name, sr_exp in (("ra1_a4_48k", 48000), ("ra2_a4_44k", 44100), ("ra3_a4_96k", 96000)):
            d, sr = basic(name)
            if d is None:
                continue
            check(name + " rate", sr == sr_exp, f"{sr} Hz")
            check(name + " silent before", db(rms(d, sr, 0.05, 0.9)) < -90, f"{db(rms(d, sr, 0.05, 0.9)):.1f} dBFS")
            check(name + " sounds", db(rms(d, sr, 1.2, 2.8)) > -40, f"{db(rms(d, sr, 1.2, 2.8)):.1f} dBFS")
            f, lvl = fundamental_near(d, sr, 1.2, 2.8, 440.0, 20)
            check(name + " pitch A4", abs(f - 440.0) < 1.5 and lvl > 20, f"{f:.1f} Hz, {lvl:.0f} dB over band")
            check(name + " stops", db(rms(d, sr, 3.3, 5.8)) < -60, f"{db(rms(d, sr, 3.3, 5.8)):.1f} dBFS")
            if name == "ra1_a4_48k":
                ref = rms(d, sr, 1.2, 2.8)
        d, sr = basic("ra4_master_02")
        if d is not None and ref:
            r = db(rms(d, sr, 1.2, 2.8)) - db(ref)
            check("ra4 Master Volume 0.2 set by REAPER", abs(r - db(0.2 / 0.85)) < 1.5, f"{r:.1f} dB, expected {db(0.2 / 0.85):.1f}")
        d, sr = basic("ra5_env_master")
        if d is not None:
            r = db(rms(d, sr, 2.2, 3.3)) - db(rms(d, sr, 1.2, 1.9))
            check("ra5 automation envelope on Master Volume", abs(r - db(0.2 / 0.85)) < 2.0, f"{r:.1f} dB after the step, expected {db(0.2 / 0.85):.1f}")
        d, sr = basic("ra6_cc11")
        if d is not None:
            r = db(rms(d, sr, 2.2, 3.3)) - db(rms(d, sr, 1.2, 1.9))
            check("ra6 CC 11 expression", abs(r - db(32 / 127)) < 2.0, f"{r:.1f} dB after CC 11 = 32, expected {db(32 / 127):.1f}")
        d, sr = basic("ra7_reopen_ra4")
        d4, sr4 = load("ra4_master_02")
        if d is not None and d4 is not None:
            # The rotary cabinet keeps turning while REAPER runs the plug-in before a render, so
            # the reopened render is neither sample-identical nor exactly as loud over a short
            # window; REAPER reads the parameter back from the restored plug-in instead.
            log = open(os.path.join(RP, "log.txt")).read()
            got = log.split("Master Volume=")[1].split()[0] if "Master Volume=" in log else "?"
            check("ra7 project reopened: Master Volume restored from the saved state", got == "0.2000",
                  f"REAPER reads {got} after reopening (saved 0.2)")
            lv = db(rms(d, sr, 1.2, 2.8)) - db(rms(d4, sr4, 1.2, 2.8))
            check("ra7 reopened render as loud as ra4", abs(lv) < 1.0, f"{lv:.2f} dB")
    if label == "burea":
        d, sr = basic("rb1_c4_ch1")
        if d is not None:
            f, lvl = fundamental_near(d, sr, 1.3, 2.8, 261.63, 15)
            check("rb1 channel 1 plays the manual at C4", abs(f - 261.63) < 2 and lvl > 15, f"{f:.1f} Hz, {lvl:.0f} dB")
            check("rb1 release tail", db(rms(d, sr, 3.02, 3.3)) > -75, f"{db(rms(d, sr, 3.02, 3.3)):.1f} dBFS after release")
            check("rb1 ends", db(rms(d, sr, 5.0, 5.9)) < -70, f"{db(rms(d, sr, 5.0, 5.9)):.1f} dBFS")
            base = rms(d, sr, 1.3, 2.8)
        d, sr = basic("rb2_c2_ch4_pedal")
        if d is not None:
            f, lvl = fundamental_near(d, sr, 1.3, 2.8, 32.7, 6)
            check("rb2 channel 4 plays the pedal (Subbas 16' at C2 = 32.7 Hz)", abs(f - 32.7) < 2 and lvl > 10, f"{f:.1f} Hz, {lvl:.0f} dB")
        d, sr = basic("rb3_c4_ch2_none")
        if d is not None:
            v = db(rms(d, sr, 1.3, 2.8))
            check("rb3 channel 2 is silent on a one-manual organ", v < -90, f"{v:.1f} dBFS")
        for name, sr_exp in (("rb4_c4_44k", 44100), ("rb5_c4_96k", 96000)):
            d, sr = basic(name)
            if d is not None:
                f, lvl = fundamental_near(d, sr, 1.3, 2.8, 261.63, 15)
                check(name + " pitch C4 at " + str(sr), abs(f - 261.63) < 2 and lvl > 15 and sr == sr_exp, f"{f:.1f} Hz, {lvl:.0f} dB")
        d, sr = basic("rb6_cc11")
        if d is not None:
            r = db(rms(d, sr, 2.3, 3.3)) - db(rms(d, sr, 1.3, 1.9))
            check("rb6 CC 11 swell on the set", r < -6, f"{r:.1f} dB after CC 11 = 32")
        d, sr = basic("rb7_chord_pedal")
        if d is not None:
            check("rb7 chord with pedal sounds", db(rms(d, sr, 1.3, 2.8)) > -40, f"{db(rms(d, sr, 1.3, 2.8)):.1f} dBFS")
    if label == "pitea":
        d, sr = basic("rc1_four_divisions")
        if d is not None:
            for ch, (a, b) in enumerate([(1.3, 2.4), (3.3, 4.4), (5.3, 6.4), (7.3, 8.4)]):
                v = db(rms(d, sr, a, b))
                check(f"rc1 channel {ch + 1} sounds on Pitea Extended", v > -60, f"{v:.1f} dBFS")


if __name__ == "__main__":
    which = sys.argv[1:] or list(RUNS)
    for label in which:
        organ, cases = RUNS[label]
        run_reaper(label, organ, cases)
        analyse(label)
    fails = [r for r in results if not r["pass"]]
    print(f"\n{len(results) - len(fails)} of {len(results)} checks passed")
    with open(os.path.join(RP, "results_" + "_".join(which) + ".json"), "w") as f:
        json.dump(results, f, indent=1)
