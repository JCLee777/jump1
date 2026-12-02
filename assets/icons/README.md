# Built-in icon style

- Use a `24 × 24` viewBox with `width="24"` and `height="24"` and keep optical bounds inside `3..21`.
- Use `currentColor` so `src/icon.rs` controls single-color and multicolor badge rendering.
- Use a consistent `1.8` stroke with `round` caps and joins for crisp legibility at 13–20 px.
- Avoid wrapping symbol icons (such as Markdown or YAML) inside outer file outlines so they stay clean inside rounded macOS-style color badges.
- Draw project-owned SVGs in this folder instead of mixing in another icon library.
