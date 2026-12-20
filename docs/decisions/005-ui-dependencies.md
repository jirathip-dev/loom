# 005: the HUD's dependencies

Status: proposed, 2026-12-19 (#139).

`loom-ui` is the in-game UI that `../architecture/crate-rules.md` left waiting for its own decision: a game's
HUD drawn in loom-render's frame, and a developer's overlay behind a feature. This record pins what it links.

| Crate | Used by | Why | Pinned |
|---|---|---|---|
| `taffy` | loom-ui | flexbox and grid layout of the HUD's boxes, text measured through its leaf callback | 0.17.0 |
| `glyphon` | loom-ui | text shaped by `cosmic-text` and drawn on `wgpu` in the HUD's own render pass | 0.12.0 |
| `egui` | loom-ui, `dev` only | the developer's overlay: frame times and a game's own debug panels | 0.38.1 |
| `egui-wgpu` | loom-ui, `dev` only | draws the overlay into loom-render's frame | 0.38.1 |

- All four are on `wgpu` 30, as loom-render is (decision 002). No GPUI and no desktop UI toolkit: the HUD is
  quads and glyphs in loom's own frame.
- `taffy` is built with default features off and `std`, `taffy_tree`, `flexbox`, `grid` and `content_size` on.
- `egui` and `egui-wgpu` are built with default features off: no default fonts (their licences are not in
  `deny.toml`) and no GL or browser backend. A game hands the overlay its font, as it hands the HUD its fonts.
- They add 61 packages to `Cargo.lock`, 276 to 337, over `.gatekeeper/deps.toml`'s `growth` of 10; the owner's
  approval goes in a `Deps: #139` commit trailer. Without `dev`, `egui` and `egui-wgpu` are not built.
- `swash` is held to `skrifa` 0.40, the version `cosmic-text` 0.19 is on, by `cargo update --precise`; else it
  takes 0.50 and adds a third `skrifa` and `read-fonts`.
- `deny.toml` skips 5 duplicate versions: `cosmic-text` 0.19's `font-types` 0.11, `read-fonts` 0.37,
  `skrifa` 0.40 and `harfrust` 0.5 next to `egui` 0.38's newer ones, and `winit` 0.30's `smol_str` 0.2 next to
  `cosmic-text`'s 0.3. A `glyphon` on a newer `cosmic-text` drops the first four.
- `loom-ui` holds no `unsafe` (R5) and reads no file (R10): fonts arrive as bytes or a caller-built
  `fontdb::Database`.
