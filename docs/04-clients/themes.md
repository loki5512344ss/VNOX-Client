# Themes and appearance

**Settings → Appearance** shows every theme as a card with a miniature preview.
The **All / Dark themes / Light themes** buttons filter the grid. Selecting a card
applies and saves it at once; the same palette is used by chat, voice rooms,
settings, dialogs and profile unlock. Text size ranges from 12 to 22 px.

There are 20 dark and 20 light built-in themes. Most are adaptations of
well-known open colour schemes; sources and licenses are listed in
[NOTICE](../../NOTICE). Text colours are adjusted where necessary to keep a
contrast of at least 4.5:1.

## Match system

With **Match system** on, you choose a pair: selecting a dark card sets the dark
theme, selecting a light card sets the light one. The client follows the desktop's
colour scheme while running (on Linux it is read from the XDG desktop portal; if
the system reports nothing, the dark theme is used).

## Your own themes

Put `.json` or `.css` files into the `vnox/themes/` directory of your
configuration directory (`$XDG_CONFIG_HOME/vnox/themes/`, by default
`~/.config/vnox/themes/`). Each file appears as a card within a second. A file may
be at most 16 KiB.

### JSON

`name` is optional (the file name is used otherwise). `colors` needs at least one
entry; names are the variables of the table below without the `--vnox-` prefix.
Colours left out come from the built-in Dark or Light theme, matching the
brightness of `bg`.

```json
{
  "name": "Harbour",
  "colors": {
    "bg": "#1c2430",
    "surface": "#161d27",
    "rail": "#11171f",
    "text": "#e6edf5",
    "accent": "#7fc8f8"
  }
}
```

### CSS

CSS themes are a restricted list of custom properties, not a browser stylesheet. Exactly one `:root { … }`
block is allowed; comments are supported. Selectors, layout rules, `@import`,
`url()`, scripts, external resources and unknown/duplicate variables are rejected.

```css
:root {
  --vnox-bg: #242424;
  --vnox-text: #eeeeee;
  --vnox-accent: #c8b797;
  --vnox-font-size: 17px;
}
```

Unspecified colors inherit the built-in Dark theme. For a complete starting
point, export a built-in theme or edit [forest.css](../../examples/themes/forest.css).
Colors support `#RGB`, `#RGBA`, `#RRGGBB` and `#RRGGBBAA` (alpha comes last).
Font size must be a finite number from `12px` to `22px`.

| Variable | Controls |
| --- | --- |
| `--vnox-bg` | Main content background |
| `--vnox-surface` | Sidebar and settings surfaces |
| `--vnox-rail` | Server rail and slider tracks |
| `--vnox-hover` | Hover backgrounds |
| `--vnox-elevated` | Raised sections and profile surfaces |
| `--vnox-input` | Inputs and controls |
| `--vnox-selected` | Selected rows and text selection |
| `--vnox-border` | Borders and dividers |
| `--vnox-accent` | Focus, actions and accents |
| `--vnox-text` | Primary text |
| `--vnox-text-secondary` | Supporting text |
| `--vnox-text-muted` | Metadata and hints |
| `--vnox-text-disabled` | Disabled/de-emphasized text |
| `--vnox-danger` | Destructive actions and errors |
| `--vnox-success` | Voice and success states |
| `--vnox-warning` | Warning states (optional in older theme files) |
| `--vnox-link` | Message link chips (optional in older theme files) |
| `--vnox-font-size` | Base text size |

## Live theme: `theme.json`

A file named `theme.json` in the `vnox/` configuration directory (next to
`themes/`) uses the JSON format above and gets its own card. While that card is
selected, every change to the file is applied within a second, so colour
generators such as matugen or pywal can drive the client: point a template at
`~/.config/vnox/theme.json`.

If the selected theme file is broken, incomplete or removed, the client shows the
reason and keeps the last colours that loaded correctly.

## CSS editor

The **Custom CSS** card opens an editor. **Preview** applies the text without
saving (closing settings restores the saved theme), **Apply** saves it and
**Reset** restores the default theme.

## Sharing

Under **Share a theme**, enter a path ending in `.json` or `.css`. **Export**
writes the current theme there, replacing an existing file. **Import** validates a
file, copies it into `themes/` without overwriting other themes and selects it.
No theme data is sent over the network. Appearance preferences are stored in
`vnox/appearance.json`.

## Profile photos

Settings → Identity offers a native photo picker, square crop with circular
preview, drag/pan, zoom and confirm/cancel. PNG, JPEG and static WebP are accepted;
SVG and animated images are rejected. Encoded input is limited to 10 MiB, image
sides to 4096 px, and decoding allocations to 64 MiB. EXIF orientation is applied
before cropping. Confirm writes a 256×256 PNG in `vnox/avatars/`, scoped to the
current identity. Cancel and validation/save failures preserve the old photo.

Photos currently affect the local own-profile display only. There is no server
profile-photo API yet, so other users/devices do not receive these photos.
