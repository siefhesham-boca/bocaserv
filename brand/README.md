# BocaServ brand (Boca Pro)

BocaServ is made by Boca Pro and uses its colours. Follow these exactly; the app's tokens in
`app/src/styles.css` are the source of truth for code.

## Logo

- `logo.svg`, `logo-1024.png`: the Boca Pro B, navy with a sky-blue corner, on a white rounded tile.
  The white tile keeps it readable on dark backgrounds; don't remove it or recolour the B.
- App icons in `app/src-tauri/icons/` are generated from `logo.svg`:
  `cd app && npx tauri icon ../brand/logo.svg` (then delete the `android/` and `ios/` folders it adds).
- Keep clear space around the tile of at least a quarter of its width. Smallest size: 16 px.

## Colours

| Name  | Hex       | Use |
|-------|-----------|-----|
| Navy  | `#0B304A` | The B, primary buttons and headings in light mode |
| Sky   | `#0E98D6` | The B's corner, focus rings, progress, selection; primary buttons in dark mode (with navy text) |
| Link  | `#0A73A3` | Link text on white (sky itself is too light for text on white) |
| White | `#FFFFFF` | Logo tile, cards in light mode |
| Green | `#1F9D5B` | Only for "running"; never decoration |
| Red   | `#D23C3C` | Only for errors and destructive actions |

Greys are navy-tinted (light: ink `#0B2233`, secondary `#4E6273`; dark: background `#081A29`, cards `#0D2335`).
Colour carries meaning (action, focus, running, error), never decoration: no gradients, no extra accent colours.

## Type and voice

- System font (SF Pro on macOS, Segoe UI on Windows), tabular numbers.
- Sentence case everywhere. Name things by what they do for the user ("Start everything", not "Execute").
- The product is "BocaServ" (one word, capital B and S); the company is "Boca Pro".
