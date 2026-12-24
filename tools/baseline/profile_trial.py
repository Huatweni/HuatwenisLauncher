"""Preview one graphics change. Use --apply only with both applications closed."""
import argparse
import csv
import os
from pathlib import Path
import re
import subprocess
import tempfile
import tomllib
from datetime import datetime

# Each trial starts from the indicated prior state. Roll back in reverse order.
TRIALS = {
    "1080p": ("for-my-love", "display", "resolution", "2560x1440", "1920x1080"),
    "balanced": ("for-my-love", "graphics", "upscaler_mode", "performance", "balanced"),
    "quality": ("for-my-love", "graphics", "upscaler_mode", "balanced", "quality"),
    "no-fg": ("for-my-love", "graphics", "frame_generation", "2x", "off"),
    "125": ("huatweni", "graphics", "view_distance", "1.50", "1.25"),
    "150": ("huatweni", "graphics", "view_distance", "1.25", "1.50"),
}


def change(data, name):
    profile, section, key, before, after = TRIALS[name]
    text = data.decode("utf-8")
    config = tomllib.loads(text)
    if config["meta"]["profile"] != profile or config["meta"]["console"] != "series-s":
        raise ValueError("Unexpected profile or console")
    if name in ("balanced", "quality") and config["display"]["resolution"] != "1920x1080":
        raise ValueError("Start this comparison at 1080p")
    if profile == "for-my-love" and (
        config["graphics"]["upscaler_mode"] not in ("performance", "balanced")
        or config["graphics"]["upscaler"] != "dlss"
        or config["graphics"]["frame_generation"] != "2x"
    ):
        raise ValueError("Start from DLSS Performance or Balanced and 2x generation")
    if config[section][key] != before:
        raise ValueError(f"Expected {key} = {before}, found {config[section][key]}")
    pattern = rf"""(?m)^([ \t]*{key}[ \t]*=[ \t]*)(["']){re.escape(before)}\2(?=[ \t]*(?:#.*)?\r?$)"""
    result, count = re.subn(pattern, lambda m: m[1] + m[2] + after + m[2], text)
    config[section][key] = after
    if count != 1 or tomllib.loads(result) != config:
        raise ValueError("Cannot isolate a single change")
    return result.encode()


def closed():
    rows = subprocess.check_output(["tasklist.exe", "/FO", "CSV", "/NH"]).decode(errors="replace")
    names = {row[0].lower() for row in csv.reader(rows.splitlines()) if row}
    if not any(n.endswith(".exe") for n in names):
        raise RuntimeError("Could not verify running apps")
    if names & {"larp.exe", "larp-alderlake.exe", "huatweni-launcher.exe", "larp-launcher.exe"}:
        raise RuntimeError("Close the game and launcher first")


def run(path, name, restore=None, apply=False):
    if path.name.lower() != "lmb.toml" or path.is_symlink():
        raise ValueError("Select the installed lmb.toml")
    current = path.read_bytes()
    if restore:
        target = restore.read_bytes()
        if change(target, name) != current:
            raise ValueError("Settings changed since this trial. Refusing to overwrite them")
    else:
        target = change(current, name)
    _, _, key, old, new = TRIALS[name]
    if restore:
        old, new = new, old
    print(f"{key} {old} -> {new}")
    if not apply:
        print("Preview only")
        return
    closed()
    folder = path.parent / "settings-backup" / datetime.now().strftime("trial-%Y%m%d-%H%M%S-%f")
    folder.mkdir(parents=True)
    backup = folder / "lmb.toml"
    backup.write_bytes(current)
    if backup.read_bytes() != current:
        raise RuntimeError("Backup verification failed")
    print("Backup", backup)
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as f:
        temp = Path(f.name)
        f.write(target)
    try:
        closed()
        if path.read_bytes() != current:
            raise RuntimeError("Settings changed while preparing the trial")
        os.replace(temp, path)
    finally:
        temp.unlink(missing_ok=True)
    if path.read_bytes() != target:
        raise RuntimeError("Verification failed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("path", type=Path)
    parser.add_argument("name", choices=TRIALS)
    parser.add_argument("--restore", type=Path, help="Original backup from this trial")
    parser.add_argument("--apply", action="store_true", help="Back up and write the preview")
    args = parser.parse_args()
    try:
        run(args.path, args.name, args.restore, args.apply)
    except (OSError, KeyError, ValueError, RuntimeError, subprocess.SubprocessError) as error:
        parser.error(str(error))
