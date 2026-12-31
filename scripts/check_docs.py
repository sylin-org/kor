"""Check KoR's Markdown navigation, inline links, headings and line references offline."""

import posixpath
import re
import sys
import unicodedata
from functools import cache
from pathlib import Path
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]
PAGES = {
    p.relative_to(ROOT).as_posix()
    for p in (
        *ROOT.glob("*.md"),
        *ROOT.glob("docs/**/*.md"),
        *ROOT.glob("core/*/README.md"),
        *ROOT.glob("pillars/*/README.md"),
        *ROOT.glob("families/*/README.md"),
        *ROOT.glob("adapters/*/README.md"),
        *ROOT.glob("poc/*/*/README.md"),
        ROOT / "llms.txt",
    )
}


@cache
def entries(folder):
    return {p.name for p in folder.iterdir()}


def local_file(name):
    """Match the exact case even on a case-insensitive checkout."""
    path = ROOT
    for part in name.split("/"):
        if not path.is_dir() or part not in entries(path):
            return False
        path = path / part
    return path.is_file() and path.resolve().is_relative_to(ROOT)


@cache
def lines(name):
    return (ROOT / name).read_text(encoding="utf-8-sig").splitlines()


def heading_slug(text):
    title = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", text).lower().strip()
    return "".join(
        c for c in title if c in " -_" or unicodedata.category(c)[0] in "LMN"
    ).replace(" ", "-")


def parse(name, errors):
    anchors, links = set(), []
    fence = None
    for number, line in enumerate(lines(name), 1):
        if fence:
            if line.strip().startswith(fence) and set(line.strip()) == {fence[0]}:
                fence = None
            continue
        if match := re.match(r" {0,3}(`{3,}|~{3,})", line):
            fence = match[1]
            continue
        if match := re.match(r"^#{1,6}\s+(.+)", line):
            base = anchor = heading_slug(match[1])
            suffix = 0
            while anchor in anchors:
                suffix += 1
                anchor = f"{base}-{suffix}"
            anchors.add(anchor)
        for dest in re.findall(r"\]\(([^)]+)\)", line):
            links.append((number, dest))
    if fence:
        errors.append(f"{name}: unclosed code fence")
    return anchors, links


def main():
    errors = []
    pages = {name: parse(name, errors) for name in sorted(PAGES)}
    graph = {name: set() for name in pages}
    checked = 0
    for name, (_, links) in pages.items():
        for number, dest in links:
            url = urlsplit(dest)
            if url.scheme in {"http", "https", "mailto"}:
                continue
            path = unquote(url.path)
            base = posixpath.dirname(name)
            target = posixpath.normpath(posixpath.join(base, path)) if path else name
            fragment = unquote(url.fragment)
            where = f"{name}:{number}: {dest}"
            checked += 1
            if url.scheme or url.netloc or not local_file(target):
                errors.append(f"{where} (expected an exact path inside KoR)")
                continue
            if target in pages:
                graph[name].add(target)
            if match := re.fullmatch(r"L(\d+)(?:-L?(\d+))?", fragment):
                if not 1 <= int(match[1]) <= int(match[2] or match[1]) <= len(lines(target)):
                    errors.append(f"{where} (invalid line range)")
            elif fragment and (target not in pages or fragment not in pages[target][0]):
                errors.append(f"{where} (missing heading)")

    seen = set()
    todo = ["README.md"]
    while todo:
        page = todo.pop()
        if page not in seen:
            seen.add(page)
            todo.extend(graph[page])
    for page in sorted(PAGES - seen):
        errors.append(f"{page}: no path from README.md")
    for problem in errors:
        print(problem, file=sys.stderr)
    print(f"Checked {checked} local links in {len(pages)} pages. {len(errors)} issues.")
    return int(bool(errors))


if __name__ == "__main__":
    sys.exit(main())
