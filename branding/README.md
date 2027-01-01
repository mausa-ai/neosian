# branding/: the logo

*neosian* is Old English for "to seek, to find, to visit". The mark shows the
moment after: a tall one bends over and has found a little one. They are
neighbours of the figures of light that stand for agents in neosian.

| file | is | for |
|---|---|---|
| `mark-colour.svg` | the mark in colour | every place that can show colours |
| `mark-small.svg` | the same, with one larger pair of eyes | browser tabs, 16 to 32 px |
| `mark.svg` | the mark, flat | places with one colour; the tall one is `currentColor`, the little one orange |
| `logo-light.svg`, `logo-dark.svg` | the mark and the whole word, for light and for dark pages | README, pages, print |
| `logo.svg` | the same, flat | as `mark.svg` |
| `avatar.svg`, `avatar.png` | the mark on a light ground, padded square, 1024 px | GitHub's avatar, app icons |
| `social-preview.png` | the logo at 1280 x 640 | GitHub's preview of a link |

`python3 branding/draw.py` writes every SVG from one set of outlines; change
them there and nowhere else. The two PNG files are taken from them in a browser
and uploaded to GitHub by hand, since it has no API for either.

## What holds it together

- **Two figures, two sizes, one bow.** The tall one's head reaches over the
  little one and both look the same way. Without the bow they are two blobs.
- **The little one's warmth lies on the tall one**, on its chin and its side.
  There is no border between light and shade.
- **The eyes are holes in the flat mark**, so that it also works where a page
  paints it through a mask in one colour.
- **The word stands whole.** The mark is not its first letter. It is drawn, not
  set, so no font enters a file.
- The flat files have no gradient, no `url(`, no `<text>` and no raster, which
  the icon generator of neosian cloud's kit asks for.
- Leave room of a quarter of the mark's height around it. Don't turn or mirror
  it, and don't change its colours.

| colour | where |
|---|---|
| `#7c5be0` to `#b18cf0` to `#f0c3ea` | the tall one |
| `#ee6f4e` to `#f7a255` to `#ffe09a` | the little one |
| `#ffc9a8` | the warmth between them |
| `#f5914e` | the little one in the flat mark |
| `#17191a`, `#f0ece4` | the word on light and on dark |

## README media (`readme/`)

Four terminal recordings, each under 15 seconds at 900 px, made with
[VHS](https://github.com/charmbracelet/vhs). They look like the
maintainer's terminal, not a recorder's default: the Calm-Dark profile
(background `#1c1917`, text `#e7e5e4`, cursor `#d6d3d1`, Terminal.app's
sixteen ANSI colours), JetBrainsMono Nerd Font at 17 px, and the starship
pill prompt in `readme/starship.toml` beside the tapes (the OS mark, the
directory, the git branch, then the arrow; no username, no clock). Each
tape's `Set Theme` and `Set FontFamily` lines carry the look; the tapes'
`Wait` lines match the prompt's arrow (U+F432).

- `record.tape`: a Claude Code turn lands as a recorded turn; `neosian
  audit` names it (setup runs off-frame).
- `left-off.tape`: the next Claude Code session recalls the recorded
  work; `neosian search` finds the turn by its words.
- `many-agents.tape`: Claude Code records a project fact; Codex opens a
  new session and answers from the same store through its startup hook;
  one `neosian audit` names both.
- `memory-write.tape`: Claude Code writes `/project/deploy` through MCP;
  `neosian memory view /` lists it and `neosian memory view
  /project/deploy` shows the saved markdown.

These are historical v1 recordings of retained memory, recording and
continuation behavior. Their tapes and rendered GIF/MP4 pairs remain as
provenance and are served from the site's pinned product release. They do
not demonstrate a v2 SDK or agent runtime.

The model-driven producer scripts and `make readme-media` retired with the
Python product in S0. Reproducing those original captures requires the
historical release checkout and its documented external client accounts;
this checkout does not run or regenerate them. A future recording refresh
must use the binary and the user's external agent, with explicit approval
for any real API cost. No provider account is needed for the product or its
default verification gates.
