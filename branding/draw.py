"""Write every file of the logo from one set of outlines: `python3 branding/draw.py`.

The pictures (avatar.png, social-preview.png) are taken from these files in a browser.
"""

import math
from pathlib import Path

# The outlines, on a square of 64.
TALL = (
    "M4.5 51C4 25.6 9.8 4.5 32.4 4.5C48.6 4.5 60 12.6 60 24C60 32.4 53.4 37.4 45.4 36.8"
    "C39.4 36.4 36.2 32.8 32 30.6C28.4 28.8 25.4 30.4 24.2 34.4C22.9 38.8 23.2 44.6 23.1 51"
    "C23 55.8 19.4 58.5 13.8 58.5C8.2 58.5 4.6 55.8 4.5 51Z"
)
LITTLE = (
    "M29.5 52C29.5 47.6 30.6 43.2 32.2 40.2C33.2 38.2 35.2 38.2 36.4 39.9L37.6 41.6"
    "C41 40.5 46.4 40.5 49.8 41.6L51 39.9C52.2 38.2 54.2 38.2 55.2 40.2"
    "C56.8 43.2 58 47.6 58 52C58 56 55.2 58.5 50.8 58.5H36.8C32.4 58.5 29.5 56 29.5 52Z"
)
# Where each eye is, and how wide and high. In one colour they need more room, and at the size
# of a browser's tab only the tall one has them.
EYES = (
    (38.6, 23.6, 2.7, 3.6),
    (48.6, 24.8, 2.7, 3.6),
    (39, 48.4, 2.3, 3),
    (47.4, 47.6, 2.3, 3),
)
HOLES_TALL = ((37.9, 23.5, 3.2, 4.2), (48.9, 24.8, 3.2, 4.2))
HOLES_LITTLE = ((38.6, 49, 2.6, 3.2), (48, 48.1, 2.6, 3.2))
EYES_SMALL = ((37.4, 23.4, 3.9, 5), (49, 24.6, 3.9, 5))
TILT = 10
# The word is drawn, not set, so no font enters a file.
WORD = (
    "M15 45V19M15 32A13 13 0 0 1 41 32V45M55 32H81A13 13 0 1 0 77.19 41.19"
    "M94 32A13 13 0 1 1 120 32A13 13 0 1 1 94 32"
    "M150.52 23.28A8 6.5 0 1 0 143 32A8 6.5 0 1 1 135.48 40.72M164 45V19M164 9h.01"
    "M179 32A13 13 0 1 1 205 32A13 13 0 1 1 179 32M205 19V45"
    "M219 45V19M219 32A13 13 0 0 1 245 32V45"
)
ORANGE, INK, OFF_WHITE = "#f5914e", "#17191a", "#f0ece4"

LIGHT = """  <defs>
    <linearGradient id="neosian-tall" x1=".15" y1="0" x2=".8" y2="1">
      <stop stop-color="#7c5be0" />
      <stop offset=".5" stop-color="#b18cf0" />
      <stop offset="1" stop-color="#f0c3ea" />
    </linearGradient>
    <linearGradient id="neosian-little" x1=".15" y1="0" x2=".8" y2="1">
      <stop stop-color="#ee6f4e" />
      <stop offset=".5" stop-color="#f7a255" />
      <stop offset="1" stop-color="#ffe09a" />
    </linearGradient>
    <radialGradient id="neosian-sheen" cx=".34" cy=".16" r=".6">
      <stop stop-color="#fff" stop-opacity=".46" />
      <stop offset="1" stop-color="#fff" stop-opacity="0" />
    </radialGradient>
    <radialGradient id="neosian-chin" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="1"
      gradientTransform="translate(45 40.5) scale(20 12.5)">
      <stop stop-color="#ffc9a8" stop-opacity=".9" />
      <stop offset=".45" stop-color="#ffc9a8" stop-opacity=".56" />
      <stop offset="1" stop-color="#ffc9a8" stop-opacity="0" />
    </radialGradient>
    <radialGradient id="neosian-side" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="1"
      gradientTransform="translate(26.5 47) scale(10 20)">
      <stop stop-color="#ffc9a8" stop-opacity=".5" />
      <stop offset=".45" stop-color="#ffc9a8" stop-opacity=".31" />
      <stop offset="1" stop-color="#ffc9a8" stop-opacity="0" />
    </radialGradient>
  </defs>
"""


def number(value: float) -> str:
    return f"{value:.2f}".rstrip("0").rstrip(".")


def hole(x: float, y: float, wide: float, high: float) -> str:
    """An eye as a part of the outline, so that what is behind shows through it."""
    turned = math.radians(TILT)
    dx, dy = -math.sin(turned) * high, math.cos(turned) * high
    top = f"{number(x - dx)} {number(y - dy)}"
    foot = f"{number(x + dx)} {number(y + dy)}"
    arc = f"A{number(wide)} {number(high)} {TILT} 1 0"
    return f"M{top}{arc} {foot}{arc} {top}Z"


def flat(little: str = ORANGE) -> str:
    """The mark in the colour of its place, and the little one in its own."""
    parts = ("currentColor", TALL, HOLES_TALL), (little, LITTLE, HOLES_LITTLE)
    return "".join(
        f'  <path fill="{fill}" fill-rule="evenodd"\n'
        f'    d="{body}{"".join(hole(*eye) for eye in eyes)}" />\n'
        for fill, body, eyes in parts
    )


def light(eyes: tuple[tuple[float, float, float, float], ...] = EYES) -> str:
    """The mark in colour: the little one's warmth lies on the tall one."""
    bodies = (("tall", TALL), ("sheen", TALL), ("chin", TALL), ("side", TALL))
    bodies += (("little", LITTLE), ("sheen", LITTLE))
    return (
        LIGHT
        + "".join(
            f'  <path fill="url(#neosian-{fill})" d="{body}" />\n'
            for fill, body in bodies
        )
        + "".join(
            f'  <ellipse cx="{x}" cy="{y}" rx="{wide}" ry="{high}" fill="#fff"'
            f' transform="rotate({TILT} {x} {y})" />\n'
            for x, y, wide, high in eyes
        )
    )


def svg(body: str, says: str, view: str = "0 0 64 64") -> str:
    note = f"  <!-- {says} Written by draw.py, which holds the outlines. -->\n"
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{view}">\n{note}{body}</svg>\n'


def long(mark: str, ink: str) -> str:
    """The mark and beside it the whole word."""
    word = (
        f'  <path fill="none" stroke="{ink}" stroke-width="6" stroke-linecap="round"\n'
        f'    stroke-linejoin="round" transform="translate(68 7)"\n    d="{WORD}" />\n'
    )
    return svg(mark + word, "The mark and the whole word.", "0 0 322 64")


def tile() -> str:
    """The mark on a light ground, for what shows a square picture."""
    ground = (
        '  <linearGradient id="neosian-ground" x1="0" y1="0" x2=".6" y2="1">\n'
        '    <stop stop-color="#fdfdff" />\n    <stop offset="1" stop-color="#e4e9f6" />\n'
        "  </linearGradient>\n"
        '  <rect x="-16" y="-16" width="96" height="96" fill="url(#neosian-ground)" />\n'
    )
    return svg(ground + light(), "The mark on a light ground.", "-16 -16 96 96")


FILES = {
    "mark.svg": svg(
        flat(),
        "The tall one has found the little one. The tall one takes the colour of its place.",
    ),
    "mark-colour.svg": svg(light(), "The tall one has found the little one."),
    "mark-small.svg": svg(
        light(EYES_SMALL), "The mark at the size of a browser's tab."
    ),
    "logo.svg": long(flat(), "currentColor"),
    "logo-light.svg": long(light(), INK),
    "logo-dark.svg": long(light(), OFF_WHITE),
    "avatar.svg": tile(),
}

if __name__ == "__main__":
    for name, text in FILES.items():
        Path(__file__).with_name(name).write_text(text)
