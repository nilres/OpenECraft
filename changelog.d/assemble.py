"""Moves the changelog fragments of changelog.d/ into CHANGELOG.md (see README.md here)."""

import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
FRAGMENTS = ROOT / "changelog.d"
CHANGELOG = ROOT / "CHANGELOG.md"


def main() -> int:
    files = sorted(p for p in FRAGMENTS.glob("*.md") if p.name != "README.md")
    if not files:
        print("No changelog fragments.")
        return 0
    bullets = []
    for path in files:
        text = path.read_text(encoding="utf-8").strip()
        if not text.startswith("- "):
            print(f"{path.name}: a fragment starts with a bullet '- '", file=sys.stderr)
            return 1
        bullets.append(text)
    lines = CHANGELOG.read_text(encoding="utf-8").splitlines(keepends=True)
    try:
        heading = next(i for i, line in enumerate(lines) if line.startswith("## "))
    except StopIteration:
        print("CHANGELOG.md has no version section", file=sys.stderr)
        return 1
    insert = heading + 1
    while insert < len(lines) and lines[insert].strip() == "":
        insert += 1
    block = "\n".join(bullets) + "\n"
    lines.insert(insert, block)
    CHANGELOG.write_text("".join(lines), encoding="utf-8")
    for path in files:
        path.unlink()
    print(f"Moved {len(files)} fragments into CHANGELOG.md under {lines[heading].strip()}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
