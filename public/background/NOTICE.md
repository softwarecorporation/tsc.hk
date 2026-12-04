# Source and third-party notices

## TSC.hk Rust runtime

`fragment.glsl` is an unchanged copy of `src/field.frag` from
[`undivisible/cool-ass-background` v0.1.2](https://github.com/undivisible/cool-ass-background/tree/4cfce05e3b0d958bf384e3f0bc970ef929098503),
revision `4cfce05e3b0d958bf384e3f0bc970ef929098503`.
`vertex.glsl` copies that revision's `src/index.js` vertex shader, with a final
newline added. Both shaders retain the upstream ISC license in `LICENSE`.

`runtime/src/background.rs` ports the upstream `createBackground` orchestration
to Rust and embeds these shader files in WASM. The site uses the upstream
five-color default palette, ASCII mode, and its existing 24 fps limit.
The pinned shader files remain intact. At compilation the Rust wrapper removes
the field's row-count clamp so its cell size stays in step with scene typography.
The glyph atlas uses full-cell glyphs; field cells and semantic characters share
14-pixel desktop / 12-pixel mobile sizing, 0.62 cell aspect and a DPR cap of 2.
The Rust runtime owns resource cleanup, resize and visibility listeners,
animation scheduling, and WebGL context recovery.

`runtime/src/text.rs` independently maps semantic DOM text to field cells,
following the DOM-owned-content approach inspected in `undivisible/undivisible.dev`
revision `615c7d30a1192eff58ab07dd13e56c90bc287640`,
`web/src/lib/visuals/ascii-text.ts`. No TypeScript compositor source is shipped.
The Rust runtime adapts the pinned field shader's glyph lookup: occupied cells
select semantic glyph indices instead of the procedural ramp. Both use the same
16-column atlas, cell geometry and field palette in one draw. A nearest-filtered
data texture stores each occupied cell's two-byte glyph index. For readability,
occupied semantic glyph cells apply
`color = mix(color, vec3(0.96, 0.95, 0.90), 0.85);`
before the existing shared atlas and ink sampling. This blends the field color
85% toward warm off-white while preserving the lattice, atlas, inversion and
motion source, and ink-strength handling.
Transparent texels retain the procedural field. Unicode characters extend the
atlas on demand. There is no raster-text overlay, line-clear mask or separate
compositing pass. HTML remains
responsible for selection, focus, links, forms and assistive
technology. Inputs and the scrollable catalog retain native text rendering.
If WebGL is unavailable or lost, normal HTML text remains visible. Text can
repaint during pause or reduced motion without advancing the field's time.

The Rust constructor paints one frame before scheduling animation. This keeps
the reduced-motion background visible when the caller immediately pauses it.
Reduced-motion resize repaints that static frame. Context loss sets
`data-background="fallback"`; successful recovery restores `"ready"` and paints
even if motion is paused. Restoration errors retain the fallback instead of
throwing from an event listener.

The site does not use palette changes, artwork extraction, media synchronization,
or Last.fm polling. Those upstream APIs are not included in the Rust runtime.
The upstream JavaScript orchestration is not shipped. Browser JavaScript is
limited to generated wasm-bindgen glue and the module initializer.

## Original upstream notice

The five-color domain-warped noise field is extracted from Max Carter's
`undivisible/undivisible.dev`, `web/src/lib/visuals/ascii-shader.ts`, revision
f72ba151b89bb76799563fc05772c1fac9e38b7f. The glyph ramp and moving inverted
geometric forms are adapted from that site's `Ascii.tsx`. The source owner
authorized this separate ISC release. This is the decorative field, not the
site's semantic text compositor, weather canvas or page-reveal sequence.

`undivisible/drift-wallpaper` revision d1be28de520b241049200e51533a3dd9de0dcc6b
was inspected before implementation. It uses winit desktop-level windows on
macOS, bottom/nonactivating windows on Windows, and macOS Spotify/Music queries
with palette transitions. This project uses the same native hosting concepts,
but contains no copied Drift source or Rust dependencies. Drift remains
MPL-2.0; its license is not replaced by this project's ISC license.

Windows builds use Microsoft.Web.WebView2 (Microsoft's BSD-style WebView2 SDK
license, distributed with the package). The WebView2 Runtime is a separately
installed Microsoft product under its own terms. .NET runtime notices ship
with self-contained Windows distributions. Android builds use the Apache-2.0
Android Gradle plugin and Android platform APIs. Build dependencies are not
bundled into the reusable website module. System fonts are used, not bundled.

Last.fm, Spotify, Apple Music, and artwork belong to their respective owners.
No album artwork, credentials, proprietary fonts, or music are bundled.
