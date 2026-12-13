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
        {"name": "ra8_editor", "notes": [], "len": 1, "shot": True},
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
        {"name": "rc2_registration_plenum", "len": 4, "notes": [[1.0, 1.5, 0, 60, 100]],
         "params": [["Registration", 1]]},
        {"name": "rc3_program_change_0", "len": 4, "notes": [[1.0, 1.5, 0, 60, 100]],
         "pcs": [[0.5, 0, 0]]},
        {"name": "rc4_editor", "notes": [], "len": 1, "shot": True},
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


# The editor's wood colours (Baroque Console skin: panel, division, band), to tell our window
# from an empty or foreign one.
EDITOR_WOOD = [(52, 33, 21), (66, 43, 27), (33, 21, 14)]


def grab_window(title_part, out):
    """Capture the first visible window whose title contains `title_part` with PrintWindow, so
    a window covered by another one (or behind a modal dialog) is still captured."""
    import ctypes
    from ctypes import wintypes
    from PIL import Image
    user32, gdi32 = ctypes.windll.user32, ctypes.windll.gdi32
    try:
        ctypes.windll.shcore.SetProcessDpiAwareness(2)
    except Exception:
        pass
    found = []

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def each(h, _):
        if user32.IsWindowVisible(h):
            n = user32.GetWindowTextLengthW(h)
            buf = ctypes.create_unicode_buffer(n + 1)
            user32.GetWindowTextW(h, buf, n + 1)
            if title_part in buf.value:
                found.append((h, buf.value))
        return True

    user32.EnumWindows(each, 0)
    if not found:
        return None
    h, title = found[0]
    r = wintypes.RECT()
    user32.GetWindowRect(h, ctypes.byref(r))
    w, ht = r.right - r.left, r.bottom - r.top
    hdc = user32.GetWindowDC(h)
    mdc = gdi32.CreateCompatibleDC(hdc)
    bmp = gdi32.CreateCompatibleBitmap(hdc, w, ht)
    gdi32.SelectObject(mdc, bmp)
    user32.PrintWindow(h, mdc, 2)  # PW_RENDERFULLCONTENT: includes the OpenGL child

    class BIH(ctypes.Structure):
        _fields_ = [("biSize", wintypes.DWORD), ("biWidth", wintypes.LONG), ("biHeight", wintypes.LONG),
                    ("biPlanes", wintypes.WORD), ("biBitCount", wintypes.WORD),
                    ("biCompression", wintypes.DWORD), ("biSizeImage", wintypes.DWORD),
                    ("biXPelsPerMeter", wintypes.LONG), ("biYPelsPerMeter", wintypes.LONG),
                    ("biClrUsed", wintypes.DWORD), ("biClrImportant", wintypes.DWORD)]

    bi = BIH(ctypes.sizeof(BIH), w, -ht, 1, 32, 0, 0, 0, 0, 0, 0)
    buf = ctypes.create_string_buffer(w * ht * 4)
    gdi32.GetDIBits(mdc, bmp, 0, ht, buf, ctypes.byref(bi), 0)
    Image.frombuffer("RGBA", (w, ht), buf, "raw", "BGRA", 0, 1).convert("RGB").save(out)
    gdi32.DeleteObject(bmp)
    gdi32.DeleteDC(mdc)
    user32.ReleaseDC(h, hdc)
    return title


def bg_fraction(path):
    from PIL import Image
    px = np.asarray(Image.open(path).convert("RGB")).reshape(-1, 3).astype(int)
    near = np.zeros(len(px), dtype=bool)
    for c in EDITOR_WOOD:
        near |= np.abs(px - np.array(c)).sum(axis=1) < 24
    return float(near.mean())


def dismiss_evaluation_reminder(pid):
    """REAPER without a licence shows a reminder once a day at start; its "Still evaluating"
    button is enabled after about ten seconds. Click that button (and only that one) in a
    window of REAPER's own process, the way a person would, so an unattended run is not left
    waiting. The owner of this test machine asked for this (2026-12-13). Returns True when
    clicked."""
    import ctypes
    from ctypes import wintypes
    user32 = ctypes.windll.user32
    BM_CLICK = 0x00F5
    hits = []

    def text(h):
        n = user32.GetWindowTextLengthW(h)
        buf = ctypes.create_unicode_buffer(n + 1)
        user32.GetWindowTextW(h, buf, n + 1)
        return buf.value

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def child(h, _):
        cls = ctypes.create_unicode_buffer(64)
        user32.GetClassNameW(h, cls, 64)
        label = text(h).replace("&", "").lower()
        if cls.value == "Button" and "still evaluating" in label:
            hits.append(h)
        return True

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def top(h, _):
        owner = wintypes.DWORD()
        user32.GetWindowThreadProcessId(h, ctypes.byref(owner))
        if owner.value == pid and user32.IsWindowVisible(h):
            user32.EnumChildWindows(h, child, 0)
        return True

    user32.EnumWindows(top, 0)
    for h in hits:
        if user32.IsWindowEnabled(h):
            user32.PostMessageW(h, BM_CLICK, 0, 0)
            return True
    return False


SHOTS = {}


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
    shot_taken = False
    reminder = False
    while time.time() - t0 < timeout:
        if not reminder and time.time() - t0 < 60 and dismiss_evaluation_reminder(proc.pid):
            reminder = True
            print(f"REAPER run {label}: evaluation reminder shown, 'Still evaluating' clicked")
        text = open(logp).read() if os.path.exists(logp) else ""
        if "GUI|open" in text and not shot_taken:
            shot_taken = True
            time.sleep(4)
            out = os.path.join(RP, f"editor_{label}.png")
            title = grab_window("CLAPi: OrganCraft", out)
            SHOTS[label] = (out, title)
        if "DONE" in text:
            break
        if proc.poll() is not None:
            break
        time.sleep(1 if time.time() - t0 < 60 else 2)
    try:
        # a run that ends with the editor open leaves REAPER running for the screenshot
        proc.wait(timeout=2 if shot_taken else 20)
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
            # Compare the mono sum: left and right carry the rotary cabinet's level modulation in
            # opposite phase, and the rotors stand at another angle in each render (REAPER runs the
            # plug-in before rendering), so the stereo power of 1.6 s differs by up to 1.4 dB
            # between two renders of the same project; the sum does not (2026-12-13, DAW_TESTS.md).
            def mono_rms(x, r):
                seg = x[int(1.2 * r):int(2.8 * r)]
                return float(np.sqrt(np.mean(seg.mean(axis=1) ** 2)))
            lv = db(mono_rms(d, sr)) - db(mono_rms(d4, sr4))
            check("ra7 reopened render as loud as ra4 (mono sum)", abs(lv) < 1.0, f"{lv:.2f} dB")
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
        found = None
        if d is not None:
            for ch, (a, b) in enumerate([(1.3, 2.4), (3.3, 4.4), (5.3, 6.4), (7.3, 8.4)]):
                v = db(rms(d, sr, a, b))
                check(f"rc1 channel {ch + 1} sounds on Pitea Extended", v > -60, f"{v:.1f} dBFS")
            found = rms(d, sr, 1.3, 2.4)
        d, sr = basic("rc2_registration_plenum")
        if d is not None and found:
            r = db(rms(d, sr, 1.3, 2.4)) - db(found)
            check("rc2 Registration parameter = Plenum is louder than the default Foundations",
                  r > 2.0, f"{r:+.1f} dB")
        d, sr = basic("rc3_program_change_0")
        if d is not None:
            v = db(rms(d, sr, 1.3, 2.4))
            check("rc3 Program Change 0 (General Cancel) silences the organ", v < -80, f"{v:.1f} dBFS")
    log = open(os.path.join(RP, "log.txt")).read() if os.path.exists(os.path.join(RP, "log.txt")) else ""
    if any(c.get("shot") for c in RUNS[label][1]):
        check(f"{label} editor opens in REAPER (CLAP gui, embedded win32)", "GUI|open" in log,
              "REAPER created the floating FX window" if "GUI|open" in log else "no editor window")
        out, title = SHOTS.get(label, (None, None))
        if out and os.path.exists(out):
            frac = bg_fraction(out)
            check(f"{label} editor painted (screenshot {os.path.basename(out)})", frac > 0.2,
                  f"{frac:.0%} of the window in the editor's wood colour; window '{title}'")
        else:
            check(f"{label} editor painted", False, "no screenshot (window not found)")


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
