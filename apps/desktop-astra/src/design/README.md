# Design systems

Every color, size, radius and font the desktop draws comes from a design system. Views read
roles from `Theme` (`th.c.brand`, `th.r.card`, `th.t.body`, `th.s.panel`) and never hold a literal,
so swapping the system restyles the whole app.

Built in:

- **Hermes Portal** (`portal.rs`, the default): the Electron desktop's redesign language, from
  `apps/desktop/src/app/redesign/tokens/` and `apps/desktop/DESIGN.md`. Navy layers, one brand
  blue, Oswald Light titles over Mona Sans, radius by role, eight accents.
- **Classic** (`classic.rs`): slate surfaces on the system font with softer corners.

## Adding your own

Drop a JSON file in `~/.hermes/desktop/design-systems/` (or `$HERMES_HOME/desktop/design-systems/`)
and pick it under Settings › Appearance. A file can `extends` another system and override only what
it changes:

```json
{
  "extends": "hermes-portal",
  "name": "midnight",
  "label": "Midnight",
  "description": "Portal with a magenta brand and rounder cards.",
  "dark": { "brand": "#ff0080", "brand_ink": "#ff80c0" },
  "light": { "brand": "#c0005f", "brand_ink": "#c0005f" },
  "radii": { "card": 10, "control": 6 },
  "fonts": { "sans": "/Library/Fonts/Inter.ttf", "sans_weights": [400, 500, 700] }
}
```

Without `extends`, every field is required. The field names are the ones in `tokens.rs`:

- `dark` / `light`: the color roles (`canvas`, `sidebar`, `stage`, `card`, `brand`, `text`, …), as
  `#rrggbb` or `#rrggbbaa`.
- `type`: sizes in points and `display_face` (use the display font for titles).
- `radii`, `space`: corner radii and layout metrics in points.
- `accents`: optional brand swatches (`name`, `fill`, `on`, `ink_light`, `ink_dark`).
- `fonts`: optional font files. `sans` may be a variable font rendered at `sans_weights`
  (regular, medium, bold); `display` at `display_weight`.

A file that fails to parse is listed under Settings with the reason; the others still load. Colors,
radii and spacing apply as soon as you pick a system; fonts apply on the next launch.
