"""Prepare one diagnostic run. Preview by default, with no installed path assumed.

With the launcher and game closed, use --enable on a backed-up lmb.toml
and --disable after the session. The launcher can rewrite comments, so removal
checks the active value. Leave flight recording off to isolate profiling overhead.
Look for "host: slow submission" in logs/play.log.err.
"""
import argparse
import os
from pathlib import Path
import re
import tempfile
import tomllib

KEY = "LARP_SLOW_SUBMIT_MS"
THRESHOLD = "12"


def profile(data: bytes, enable: bool) -> bytes:
    text = data.decode("utf-8-sig")
    config = tomllib.loads(text)
    options = config.get("overrides")
    if not isinstance(options, dict):
        raise ValueError("Expected an [overrides] table")
    if enable:
        if KEY in options:
            raise ValueError("Existing slow submission override left untouched")
        header = re.search(r"(?m)^\[overrides\][ \t]*(\r?\n)", text)
        if not header:
            raise ValueError("Expected a separate [overrides] header")
        line = f'{KEY} = "{THRESHOLD}"' + header[1]
        text = text[:header.end()] + line + text[header.end():]
        options[KEY] = THRESHOLD
    else:
        if options.get(KEY) != THRESHOLD:
            raise ValueError("Expected the temporary 12 ms override")
        text, count = re.subn(r'(?m)^LARP_SLOW_SUBMIT_MS[ \t]*=[ \t]*"12"[ \t]*(?:\r?\n|$)', "", text)
        if count != 1:
            raise ValueError("Ambiguous override, leaving settings untouched")
        del options[KEY]
    if tomllib.loads(text) != config:
        raise ValueError("Unexpected change to unrelated settings")
    return text.encode("utf-8-sig" if data.startswith(b"\xef\xbb\xbf") else "utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("settings", type=Path)
    actions = parser.add_mutually_exclusive_group()
    actions.add_argument("--enable", action="store_true")
    actions.add_argument("--disable", action="store_true")
    args = parser.parse_args()
    path = args.settings.resolve()
    try:
        original = path.read_bytes()
        updated = profile(original, not args.disable)
        if not (args.enable or args.disable):
            print(f'Preview only. Would add {KEY} = "{THRESHOLD}" under [overrides].')
            return
        with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as out:
            staged = Path(out.name)
            out.write(updated)
        try:
            if path.read_bytes() != original:
                raise ValueError("Settings changed during preparation")
            os.replace(staged, path)
        finally:
            staged.unlink(missing_ok=True)
        print("Enabled for upcoming runs. Use --disable after playing." if args.enable else "Disabled.")
    except (OSError, ValueError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
