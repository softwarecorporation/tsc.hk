# tsc.hk — moonshine site

Rust site using crepuscularity SSR, a site-scoped Rust Moonshine transport, and rs_ai. The same application supports native processes and Cloudflare Workers WASM. Browser application logic compiles from Rust to WASM. Bun runs development HTTP tests, not the application server.

## Quick start

```bash
bun install

bun run build:runtime
bun run build:site

# Native development server (rebuild/restart after edits)
bun run dev

# Production server
bun run start
```

The server listens on `HOST` (default `127.0.0.1`) and `PORT` (default 4000). `PORT=0` selects an ephemeral port. `TSC_PUBLIC_DIR` overrides the public asset root.

## Project structure

```
tsc-hk/
  site/src/main.rs      # native launcher
  site/src/lib.rs       # shared routes, AI action, native server, static export
  site/src/edge.rs      # Cloudflare Fetch event and rs_ai WASM transport adapter
  site/src/moonshine.rs # Moonshine HTTP contract, filesystem or Workers Assets
  site/src/render.rs    # crepuscularity SSR and metadata for every page
  site/src/projects.rs  # 28-project catalog
  site/src/knowledge.rs # bounded local Markdown retrieval for AI grounding
  site/knowledge/      # pinned public READMEs, business context and source notes
  studio.crepus         # showcase scene template
  telekinesis.crepus    # retained /telekinesis/ guide
  runtime/src/          # Rust/WASM navigation, AI form, WebGL orchestration
  public/background/   # pinned upstream GLSL, ISC license and notices
  public/              # styles, fonts, public records, generated pkg/ glue
  test/                # black-box HTTP tests of compiled native processes
  ir-gen/              # native View IR compatibility generator
  src/generated/       # generated compatibility IR, not the runtime renderer
```

## Architecture

- `site/` renders the embedded `.crepus` templates natively through `crepuscularity-web`. Templates contain semantic headings and landmarks directly; there is no TypeScript HTML rewriter.
- `site/src/moonshine.rs` ports the site's used Moonshine 0.4.1 HTTP contract onto Axum/Tokio. Its scope and retained ISC notice are in `site/MOONSHINE.md`. It is not a port of the full JavaScript framework.
- `runtime/src/background.rs` owns the upstream shader's WebGL lifecycle, atlas, animation, pause, resize, visibility, and context recovery. The actual GLSL assets are embedded in WASM. Only generated wasm-bindgen glue and a minimal initializer execute JavaScript; no handwritten background JavaScript is shipped.
- `POST /api/ask` calls rs_ai using server-only provider credentials. Tests remove credentials; do not make paid AI calls in automatic tests.
- `site/src/knowledge.rs` retrieves from compile-time embedded public Markdown within a 24 KB budget. Corpus provenance and private-source limitations are in `site/knowledge/README.md`.
- `runtime/src/text.rs` maps semantic DOM characters into the background's shared glyph atlas and per-cell index texture; HTML retains selection, focus and links. Inputs and the catalog stay native. `runtime/src/title.rs` restores the original title scramble/copy interaction.
- `--export <directory>` copies assets and renders all pages, including the legacy guide. `bun run build` exports to `dist/` for the Pages workflow. Static Pages cannot execute the Rust server or AI action.
- `ir-gen/` retains the native IR_VERSION 7 compatibility export to `src/generated/`. `bun run build:ir` regenerates it; the site runtime does not consume it.

Frontpage hosts are Workers on the Undivisible CF account, not this Pages repo: `telekinesis.tsc.hk` and `tk.tsc.hk` → Worker `telekinesis`; `cloud.tk.tsc.hk` → Worker `tk-cloud` (not `cloud.tsc.hk`) (`softwarecorporation/tk-cloud`). `cloud.tk.tsc.hk` needs Total TLS/ACM (Universal SSL only covers `*.tsc.hk`).

## Dependencies

Application dependencies are Rust crates in `site/Cargo.toml` and `runtime/Cargo.toml`. Root npm dependencies are development-only Bun types and TypeScript for the HTTP tests. Preserve the upstream shader license and pinned provenance in `public/background/`.

## Quality gates

```bash
bun run build:ir
bun run build:runtime
bun run build:site
cargo fmt --check --manifest-path site/Cargo.toml
cargo fmt --check --manifest-path runtime/Cargo.toml
cargo test --locked --manifest-path site/Cargo.toml
cargo test --locked --manifest-path runtime/Cargo.toml
cargo check --locked --lib --target wasm32-unknown-unknown --manifest-path site/Cargo.toml
bun run typecheck
bun test
bun run build
```

## Moonshine

Moonshine is a ground-up, Bun-first web framework built from a hyperminimal signal kernel. Start with signals; add only the routing, rendering, server, compiler, and deployment layers your project needs.

<https://github.com/softwarecorporation/moonshine>
