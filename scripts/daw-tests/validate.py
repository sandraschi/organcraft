"""Run clap-validator on the installed OrganCraft.clap twice: with the built-in tonewheel sound
and with a GrandOrgue set loaded through ORGANCRAFT_ORGAN. Prints the counts and every test that
did not succeed; writes the full JSON next to the other DAW test output."""
import json, os, subprocess, tempfile

V = os.environ.get("CLAP_VALIDATOR", os.path.expandvars(r"%USERPROFILE%\.cargo\bin\clap-validator.exe"))
P = os.environ.get("ORGANCRAFT_CLAP", os.path.expandvars(r"%LOCALAPPDATA%\Programs\Common\CLAP\OrganCraft.clap"))
BASE = os.environ.get("ORGANCRAFT_DAW_OUT", os.path.join(tempfile.gettempdir(), "organcraft-daw-tests"))
BUREA = os.environ.get("ORGANCRAFT_TEST_BUREA", os.path.join(os.path.expanduser("~"), r"GrandOrgue\organs\Burea_Funeral_Chapel\burea_gravkapell.organ"))
os.makedirs(BASE, exist_ok=True)

failed = 0
for label, organ in [("tonewheel", None), ("burea", BUREA)]:
    env = dict(os.environ)
    env.pop("ORGANCRAFT_ORGAN", None)
    if organ:
        env["ORGANCRAFT_ORGAN"] = organ
    p = subprocess.run([V, "validate", "--json", P], capture_output=True, text=True, env=env, timeout=900)
    data = json.loads(p.stdout)
    with open(os.path.join(BASE, f"validator_{label}.json"), "w") as f:
        json.dump(data, f, indent=1)
    counts = {}
    for r in data["results"]:
        counts[r["status"]["code"]] = counts.get(r["status"]["code"], 0) + 1
    print(label, counts)
    for r in data["results"]:
        code = r["status"]["code"]
        if code != "success":
            kind = next(iter(r["test"]))
            print("  ", code, kind, r["test"][kind].get("test"), "|", (r["status"]["details"] or "")[:160])
            if code not in ("skipped",):
                failed += 1
print("not passed (other than skipped):", failed)
raise SystemExit(1 if failed else 0)
