"""Regenerates the SVG files in this folder from the web UI's icon set.

Source of truth: web/src/components/Icons.tsx (every `export const <Name>Icon`). Each icon becomes
`<kebab-name>.svg` with the shared `base()` attributes (24-unit viewBox, no fill, 1.75 stroke,
round caps and joins) and `currentColor` replaced by white, so Rust can rasterise a white mask
and tint it at draw time (`android-egui/src/icons.rs`). `OrbitMark` is not exported here: its
gradients follow the live agent palette, so Rust paints it with meshes.

Usage (from the repo root): python android-egui/assets/icons/gen_icons.py
"""

import pathlib
import re

HERE = pathlib.Path(__file__).resolve().parent
SRC = HERE.parents[2] / "web" / "src" / "components" / "Icons.tsx"

HEAD = (
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" '
    'stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">'
)


def kebab(name: str) -> str:
    return re.sub(r"(?<!^)(?=[A-Z])", "-", name).lower()


def jsx_to_svg(body: str) -> str:
    body = re.sub(r"\b(stroke|fill|stop)([A-Z][a-z]+)=", lambda m: f"{m.group(1)}-{m.group(2).lower()}=", body)
    body = body.replace('"currentColor"', '"#fff"')
    return " ".join(line.strip() for line in body.strip().splitlines())


def main() -> None:
    text = SRC.read_text(encoding="utf-8")
    pattern = re.compile(r"export const (\w+)Icon: React\.FC<IconProps> = .*?<svg \{\.\.\.base\(size, className\)\}>(.*?)</svg>", re.S)
    names = []
    for m in pattern.finditer(text):
        name, body = m.group(1), m.group(2)
        out = HERE / f"{kebab(name)}.svg"
        with open(out, "w", encoding="utf-8", newline="\n") as f:
            f.write(f"{HEAD}{jsx_to_svg(body)}</svg>\n")
        names.append(name)
    print(f"{len(names)} icons: {', '.join(names)}")


if __name__ == "__main__":
    main()
