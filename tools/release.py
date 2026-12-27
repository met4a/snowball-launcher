"""Builds what a Windows release of the launcher needs, into dist/. Nothing is uploaded.

    python tools/release.py --pubkey <file>

Set CARGO_PACKAGER_SIGN_PRIVATE_KEY to the private key file and CARGO_PACKAGER_SIGN_PRIVATE_KEY_PASSWORD to
its password first (`cargo packager signer generate` makes a pair). Launchers only install updates signed with
the key whose public half they were built with, so every release needs the same pair.

The release on GitHub is tagged with the version number and holds every file of dist/:
latest.json is what installed launchers check, changelog.json is their changelog page.
"""
import argparse, datetime, hashlib, json, os, re, shutil, subprocess, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MANIFEST = ROOT / "packages" / "oneclient_app" / "Cargo.toml"
DIST = ROOT / "dist"
RELEASES = "https://github.com/met4a/snowball-launcher/releases/download"
# Releases before this one are the project this launcher was forked from
FIRST_VERSION = (3, 0, 0)


def run(*command, **more):
    print(">", *command)
    subprocess.run(command, cwd=ROOT, check=True, **more)


def version():
    text = (ROOT / "Cargo.toml").read_text("utf-8")
    return re.search(r'^\[workspace\.package\].*?^version = "([^"]+)"', text, re.M | re.S)[1]


def changelog():
    parts = re.split(r"^## (\d+\.\d+\.\d+)[^\n]*\n", (ROOT / "CHANGELOG.md").read_text("utf-8"), flags=re.M)[1:]
    entries = [{"version": v, "body": body.strip()} for v, body in zip(parts[::2], parts[1::2])]
    return [e for e in entries if tuple(map(int, e["version"].split("."))) >= FIRST_VERSION]


def package():
    """Packages with Microsoft's runtime files beside the launcher, so players need no separate download"""
    before = MANIFEST.read_bytes()
    try:
        run(sys.executable, "distribution/windows/bundle-crt.py")
        run("cargo", "packager", "--release", "-p", "oneclient_app", "--formats", "nsis")
    finally:
        MANIFEST.write_bytes(before)


def main():
    args = argparse.ArgumentParser()
    args.add_argument("--pubkey", type=Path, required=True)
    args = args.parse_args()
    assert os.environ.get("CARGO_PACKAGER_SIGN_PRIVATE_KEY"), "CARGO_PACKAGER_SIGN_PRIVATE_KEY is not set"

    number, entries = version(), changelog()
    assert entries and entries[0]["version"] == number, f"CHANGELOG.md does not start with {number}"

    run("cargo", "build", "--release", "-p", "oneclient_app", "--bin", "snowball_client",
        env={**os.environ, "SNOWBALL_UPDATER_PUBKEY": args.pubkey.read_text().strip()})
    release = ROOT / "target" / "release"
    for old in release.glob("*-setup.exe*"):
        old.unlink()
    package()

    built = next(release.glob(f"*{number}*-setup.exe"))
    shutil.rmtree(DIST, ignore_errors=True)
    DIST.mkdir()
    setup = DIST / f"SnowballClient-{number}-setup.exe"
    shutil.copy2(built, setup)
    latest = {
        "version": number,
        "notes": entries[0]["body"],
        "pub_date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "platforms": {"windows-x86_64": {
            "signature": Path(f"{built}.sig").read_text().strip(),
            "url": f"{RELEASES}/{number}/{setup.name}",
            "format": "nsis",
        }},
    }
    (DIST / "latest.json").write_text(json.dumps(latest, indent=2), "utf-8")
    (DIST / "changelog.json").write_text(json.dumps(entries, indent=2, ensure_ascii=False), "utf-8")
    digest = hashlib.sha256(setup.read_bytes()).hexdigest()
    (DIST / "SHA256SUMS.txt").write_text(f"{digest}  {setup.name}\n", "utf-8", newline="\n")
    print(f"{setup.name}: {setup.stat().st_size / 1e6:.0f} MB, sha256 {digest}")


if __name__ == "__main__":
    main()
