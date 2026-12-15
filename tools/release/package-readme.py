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
    chunks = source.split("```")
    for i in range(0, len(chunks), 2):
        chunks[i] = re.sub(r"\]\(([^)]+)\)", absolute, chunks[i])
    return "```".join(chunks)


if __name__ == "__main__":
    # Binding READMEs are maintained independently from registry descriptions.
    output = ROOT / "dist/registry/README.md"
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_bytes(render().encode("utf8"))
