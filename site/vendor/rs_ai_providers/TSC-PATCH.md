# rs_ai_providers 0.3.4 patch

Source: the published crates.io `rs_ai_providers` 0.3.4 package, licensed ISC.
The package records Git revision `8b2ed4b05e18909bd1156884d3739f069e12f81f`
with a dirty worktree. The published crate, not that Git revision, is the source
of this copy. `Cargo.toml.orig`, source, tests, and license are retained.

The only source change is in the WASM generation transport in `src/browser.rs`:
`RequestRedirect::Error` becomes `RequestRedirect::Manual`. Cloudflare Workers
rejects `error` during Request construction. Manual redirects preserve the
no-follow rule: a redirect response is not successful and `send` returns an
error without sending the API-key header to its destination.

The site uses non-streaming generation. The unused streaming transport remains
upstream code and is not claimed to support Workers. Native requests retain
their existing no-redirect policy.
