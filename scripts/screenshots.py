"""Screenshots of the OrganCraft window, taken by the app itself over its control port.

Starts `organcraft --control PORT` with private settings (your own window settings are not
touched), optionally loads an organ, then for each page and skin asks the window to show it
(`ui.page`, `ui.skin`, `ui.zoom`) and to photograph itself (`ui.screenshot`).

    python scripts/screenshots.py --out shots --pages console,library,score --skins light,baroque
    python scripts/screenshots.py --organ "C:/.../PiteaMHS20250727.orgue::PiteaExtended.organ"

Needs a built `organcraft` (target/release by default, or --exe).
"""
import argparse, json, os, socket, subprocess, sys, tempfile, time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE = os.path.join(ROOT, "target", "release", "organcraft.exe" if os.name == "nt" else "organcraft")


def call(port, command, params=None, timeout=120):
    with socket.create_connection(("127.0.0.1", port), timeout=timeout) as c:
        c.sendall((json.dumps({"command": command, "params": params or {}}) + "\n").encode("utf-8"))
        reply = json.loads(c.makefile(encoding="utf-8").readline())
    if not reply.get("ok"):
        raise RuntimeError(f"{command}: {reply.get('error')}")
    return reply.get("result")


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--exe", default=EXE)
    ap.add_argument("--out", default="shots")
    ap.add_argument("--port", type=int, default=47131)
    ap.add_argument("--pages", default="console,library,music,score")
    ap.add_argument("--skins", default="light,baroque")
    ap.add_argument("--zoom", type=float, default=1.0)
    ap.add_argument("--organ", help="an organ to load first (what organ.load takes)")
    ap.add_argument("--welcome", action="store_true", help="show the first-run Welcome as a new user sees it")
    a = ap.parse_args()
    os.makedirs(a.out, exist_ok=True)
    home = tempfile.mkdtemp(prefix="organcraft-shots-")
    if not a.welcome:
        # A fresh settings folder opens the first-run Welcome over every page; mark it seen.
        os.makedirs(os.path.join(home, "organcraft"), exist_ok=True)
        with open(os.path.join(home, "organcraft", "ui.json"), "w", encoding="utf-8") as f:
            json.dump({"onboarded": True, "show_welcome": False}, f)
    env = dict(os.environ, LOCALAPPDATA=home, APPDATA=home, XDG_CONFIG_HOME=home)
    app = subprocess.Popen([a.exe, "--control", str(a.port)], env=env)
    try:
        for _ in range(60):
            try:
                call(a.port, "ui.state", timeout=5)
                break
            except OSError:
                time.sleep(0.5)
        else:
            sys.exit("the window's control port did not answer")
        if a.organ:
            print("loading", a.organ)
            call(a.port, "organ.load", {"path": a.organ}, timeout=600)
        call(a.port, "ui.zoom", {"zoom": a.zoom})
        for skin in a.skins.split(","):
            call(a.port, "ui.skin", {"skin": skin})
            for page in a.pages.split(","):
                state = call(a.port, "ui.page", {"page": page})
                time.sleep(1.0)  # let the page draw (images, the score) before the photograph
                path = os.path.abspath(os.path.join(a.out, f"{page}-{skin}.png"))
                if os.path.exists(path):
                    os.remove(path)
                shot = call(a.port, "ui.screenshot", {"path": path})
                print(f"{state['page']} in {state['skin']}: {path} ({shot['width']} x {shot['height']})")
    finally:
        app.kill()


if __name__ == "__main__":
    main()