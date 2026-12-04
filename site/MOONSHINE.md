# Moonshine Rust transport

`src/moonshine.rs` is a site-scoped Rust port of the HTTP behavior used from
`@tschk/moonshine-server` 0.4.1. It runs in the native site process on Axum and
Tokio. There is no Bun process, JavaScript renderer, or loopback HTTP proxy.

The Cloudflare WASM build uses the same routes and response finalization. Its
static fallback reads the Workers Assets binding instead of a filesystem.
Crepuscularity still renders pages inside Rust on each request. Generated
workers-rs JavaScript bridges the Cloudflare Fetch event to WASM.

The port follows `packages/server/src/pipeline.ts` and `static.ts` in
[softwarecorporation/moonshine](https://github.com/softwarecorporation/moonshine/tree/53414db2bd1d37a0f4543c896b7dc5acfd50a566/packages/server/src).
The npm 0.4.1 source was also inspected before the port.

## Supported contract

- Native route services dispatch GET, HEAD, and the AI POST action. Unsupported
  methods return 405 with an accurate `Allow` header.
- Legacy read-only URLs redirect to canonical paths with their query intact.
- Rendered catalog and sitemap routes take precedence over stale public files.
- Static paths are decoded per segment. Dotfiles, traversal, embedded separators,
  directories, and symlinks that escape the canonical public root are rejected.
- Assets have explicit MIME types and Moonshine's `nosniff`, frame-denial, and
  referrer-policy headers. WASM is served as `application/wasm`.
- HEAD retains GET status and headers without a body, including redirects and
  error responses. Unknown pages return the site's noindex HTML 404.
- Native crepuscularity renders both scene pages and the legacy guide. The
  templates carry their own semantic landmarks and headings.

This is not a port of Moonshine's client signal kernel, React adapter, generic
JavaScript loader chains, compiler, or unused deployment adapters. Application
routes use native Rust handlers instead of JavaScript module callbacks.

`test/site.test.ts` and `test/seo.test.ts` exercise the compiled native process
over HTTP. Bun is a development test runner only, not an application runtime.

## Upstream license

ISC License

Copyright (c) 2026 The Software Company of Hong Kong

Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES WITH
REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY
AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY SPECIAL, DIRECT,
INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES WHATSOEVER RESULTING FROM
LOSS OF USE, DATA OR PROFITS, WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR
OTHER TORTIOUS ACTION, ARISING OUT OF OR IN CONNECTION WITH THE USE OR
PERFORMANCE OF THIS SOFTWARE.
