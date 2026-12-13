"""Render the repository README as portable Markdown for both registries."""
import re
from pathlib import Path
import tomllib

ROOT = Path(__file__).resolve().parents[2]
version = tomllib.loads((ROOT / "Cargo.toml").read_text("utf8"))["workspace"]["package"]["version"]
base = f"https://github.com/eastlighting1/Plugness/blob/v{version}/"


def absolute(match):
    url = match[1]
    if url.startswith(("https://", "http://", "mailto:")):
        return match[0]
    path = url.split("#")[0] or "README.md"
    if not (ROOT / path).is_file():
        raise ValueError(f"Missing README target: {path}")
    return "](" + base + ("README.md" if url.startswith("#") else "") + url + ")"


def render():
    source = (ROOT / "README.md").read_text("utf8")
    header, body = source.split("</p>\n\n`Plugness`", 1)
    header = re.sub(r"<h1[^>]*>(.*?)</h1>", r"# \1", header)
    header = re.sub(r'<img src="([^"]+)" alt="([^"]+)">', r"![\2](\1)", header)
    header = re.sub(r'<a href="([^"]+)">(.*?)</a>', r"[\2](\1)", header)
    header = re.sub(r"<strong>(.*?)</strong>", r"**\1**", header)
    header = re.sub(r"</?p[^>]*>", "", header)
    header = "\n\n".join(" ".join(p.split()) for p in header.split("\n\n") if p.strip())
    markdown = header + "\n\n`Plugness`" + body
    chunks = markdown.split("```")
    for i in range(0, len(chunks), 2):
        chunks[i] = re.sub(r"\]\(([^)]+)\)", absolute, chunks[i])
    return "```".join(chunks)


if __name__ == "__main__":
    content = render().encode("utf8")
    for package in ("python", "node"):
        (ROOT / "bindings" / package / "README.md").write_bytes(content)
