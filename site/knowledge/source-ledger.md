# Project sources

This reference covers the 28 entries in `site/src/projects.rs`: 26 repository-backed projects, the aurora-lite integration offering, and the verified `undivisible/rs_ai` SDK.

## Scope and classification

The public [tsc.hk homepage](https://tsc.hk/) supplies the original project inventory. The [softwarecorporation repository inventory](https://api.github.com/orgs/softwarecorporation/repos?per_page=100) supplies repository descriptions, archive flags, and additional work, including Roundhouse. Project summaries use the READMEs below rather than unverified performance claims.

The GitHub API resolves [tschk/tsc.hk](https://api.github.com/repos/tschk/tsc.hk) to [softwarecorporation/tsc.hk](https://github.com/softwarecorporation/tsc.hk). `softwarecorp/tsc.hk` returns 404. Some live-site links retain the old `tschk` owner.

Families describe subject matter, not release maturity or ownership. Agents contains user-facing agent hosts. Systems contains operating systems and the Nexnet network. Interfaces contains UI frameworks, shells, and integration offerings. Compilers contains compilation, bindings, and code-generation tools. Infrastructure contains reusable engines, libraries, and the hosted workspace control plane. Research contains experiments. Contributions distinguishes upstream work from original organization projects.

“Active development” is an editorial label for maintained work, not a stability, production-readiness, or feature-completeness guarantee. Linked product domains are source-record destinations; availability and product behavior were not tested. README links pin the inspected revisions.

## Agents

- **telekinesis** — https://telekinesis.tsc.hk/ — [README](https://github.com/softwarecorporation/telekinesis/blob/9dae076dce20d1140f9a7a9ddaa4339603c70e23/README.md#L1-L11). CLI and terminal UI host for rotary, not the harness library itself.
- **apollo** — https://apollo.tsc.hk/ — [README](https://github.com/softwarecorporation/apollo/blob/3bc3b75e70758f10d3d0dd1f67e0651a82e82fdc/README.md#L1-L39). Local-first runtime with messaging integrations. Telegram and CLI are the default channels exercised against real services; other channels have mock-server conformance coverage. No binary-size or latency claims are carried into the portfolio.
- **Roundhouse** — https://roundhouse.tsc.hk/ — [README](https://github.com/softwarecorporation/roundhouse/blob/925b6ef6bb97fab1ce47e3a84ac7ca6d5caba902/README.md#L1-L35). Monitoring and permission-gated operations product built on rotary. Managed platform and self-managed hosts are distinct. Source packages are not published registry releases. Reportroom is its isolated example application, not another flagship. Roundhouse is present in the organization but absent from the inspected homepage.

## Systems

- **nexnet** — https://nexnet.tsc.hk/ — [README](https://github.com/softwarecorporation/nexnet/blob/30441c8cada543d992791c7604360eb8fa5cc5eb/README.md#L1-L24). Social/chat network product. The implementation uses an in-memory development chain, not a consensus chain.
- **alpenglow** — https://alpenglow.tsc.hk/ — [README](https://github.com/softwarecorporation/alpenglow/blob/a8df805f007ec345d5d2d2e0645edd8ea31c2eb3/README.md#L1-L12). Linux distribution. Desktop images and graphical features are unstable and testing-only. Boot-time claims are omitted.
- **soliloquy** — https://github.com/softwarecorporation/soliloquy — [README](https://github.com/softwarecorporation/soliloquy/blob/73ddfa944a1fc8ead57f1998ef48ea416fd9a587/README.md#L1-L15). Early-stage desktop environment and browser shell. The README places the installable OS, kernel policy, and system services in Alpenglow; this supersedes the homepage's description of Soliloquy as an OS.
- **space** — https://space.tsc.hk/ — [README](https://github.com/softwarecorporation/space/blob/de5e70a19b96da18ea409c25504056e528cc1d2b/README.md#L1-L15). Experimental component OS built around Inauguration, SCI, a component runtime, and a nanokernel. Not an application or compatibility library.
- **subspace** — https://github.com/softwarecorporation/subspace — [README](https://github.com/softwarecorporation/subspace/blob/ea1ac5d2be98927d2ecbce6fd908b0506d323fef/README.md#L1-L33). Embedded runtime and research OS described as a developer preview. Distinct from general-purpose Space. Initial target and roadmap statements are not treated as broad hardware support.

## Interfaces

- **alpenglowed** — https://github.com/softwarecorporation/alpenglowed — [README](https://github.com/softwarecorporation/alpenglowed/blob/8659ddd00ff731ef63e109e863344fdf9234eaf2/README.md#L1-L11). User-facing Wayland shell and launcher, not a separate Linux distribution.
- **crepuscularity** — https://crepuscularity.tsc.hk/ — [README](https://github.com/softwarecorporation/crepuscularity/blob/e3ac4b1c414a16681cb2ed25aeb84df29298b6f3/README.md#L1-L9). UI toolkit infrastructure. Explicitly unstable before 1.0; APIs and template semantics may change.
- **aurorality** — https://github.com/softwarecorporation/aurorality — [README](https://github.com/softwarecorporation/aurorality/blob/c69758d0866e87eae2e52f05b54ae85fc9873522/README.md#L1-L10). SwiftUI and Rust shell for `.crepus` templates, associated with crepuscularity.
- **crepuscularity + aurora lite** — https://crepuscularity.tsc.hk/docs/lite.html — [homepage offering record](https://tsc.hk/). Separate portfolio entry for the named integration offering, not evidence of a standalone repository or independent product. The homepage describes native UI integration for existing Electron apps and websites while retaining JavaScript or TypeScript backends. Compatibility was not independently tested.
- **moonshine** — https://moonshine.tsc.hk/ — [README](https://github.com/softwarecorporation/moonshine/blob/53414db2bd1d37a0f4543c896b7dc5acfd50a566/README.md#L1-L8). UI/web framework infrastructure, not an end-user application. Its signal-only kernel has opt-in framework and deployment layers.

## Compilers

- **inauguration** — https://inauguration.tsc.hk/ — [README](https://github.com/softwarecorporation/inauguration/blob/867faf20c9bcda8f4b7a9375b89508ab0ce28dd1/README.md#L24-L78). Compiler toolchain with shared Core IR, native output, and JIT execution. Language support varies. A complete native self-build remains blocked by standard-library coverage; no universal language-completeness or self-hosting claim is included.
- **equilibrium** — https://eq.tsc.hk/ — [README](https://github.com/softwarecorporation/equilibrium/blob/9ad0d42aaf4647ec7c99ee6b98e0f9ca2e92293c/README.md#L1-L11). C-ABI interoperability infrastructure. Header synthesis depends on source-language support; some paths require a supplied header.
- **eqswift** — https://github.com/softwarecorporation/eqswift — [README](https://github.com/softwarecorporation/eqswift/blob/6cf2980f5e516fcd8ad3a6aea83ba3ffc0724537/README.md#L1-L15). Rust-to-Swift export and packaging tool. Apple packaging requires macOS and Xcode.
- **eqts** — https://github.com/softwarecorporation/eqts — [README](https://github.com/softwarecorporation/eqts/blob/0a37039fd43730790c33db61647de72beb20fe97/README.md#L1-L5). Rust API adapters for TypeScript hosts. A bindings tool, not an agent host or application runtime.
- **rig** — https://github.com/softwarecorporation/rig — [README](https://github.com/softwarecorporation/rig/blob/1e96951605c53dffbc939c10e5730d4c05413f9f/README.md#L1-L12). Native dependency-management CLI built on equilibrium. Not the unrelated similarly named agent framework.
- **sdkkit** — https://github.com/softwarecorporation/sdkkit — [README](https://github.com/softwarecorporation/sdkkit/blob/6ac0b75211bef19f9df921c8de6e7838afce4295/README.md#L1-L23). Early standalone contract generator. Output includes typed contracts and manifests, not service behavior, HTTP clients, authentication, or complete executable SDKs.

## Infrastructure

- **tk-cloud** — https://cloud.tk.tsc.hk/ — [README](https://github.com/softwarecorporation/tk-cloud/blob/056e18517aec914b8bddc2d358a936254e2150e1/README.md). Hosted control plane in the Telekinesis family. README calls the hosted layer private; public API access to its records does not establish licensing or general availability. Default durable isolate-shell and optional paid Linux compute are distinct. The README contains conflicting isolate-js status statements, so that backend is not advertised here.
- **rv8** — https://github.com/softwarecorporation/rv8 — [README](https://github.com/softwarecorporation/rv8/blob/6b9caac0c8a2ffa74887562f102123bd14f38ed2/README.md#L1-L13). Browser engine for shells, not a standalone consumer browser. README retains historical owner names.
- **rotary** — https://github.com/softwarecorporation/rotary — [README](https://github.com/softwarecorporation/rotary/blob/3075fe30b88fe7461ab27b5f6ff96cfe0ae2fc69/README.md#L1-L20). Rust library published as `rx4`. Telekinesis, Apollo, and Roundhouse supply host experiences; the engine leaves policy and UI to hosts. Native and Wasm-lite capabilities differ.
- **zkr** — https://github.com/softwarecorporation/zkr — [README](https://github.com/softwarecorporation/zkr/blob/96cba323620d583bb7357268f546c739ec37097c/README.md#L1-L17). Temporal memory engine and CLI. Evidence remains authoritative; indexes and summaries are rebuildable projections.
- **praefectus** — https://github.com/softwarecorporation/praefectus — [README](https://github.com/softwarecorporation/praefectus/blob/91d19085ccd72888ba444065359c09ffe937544a/README.md#L1-L25). Host-authorized computer-use executor, not an autonomous agent. At-most-once dispatch does not guarantee transactional desktop actions or a known outcome after interruption.
- **darash** — https://darash.tsc.hk/ — [README](https://github.com/softwarecorporation/darash/blob/f04b978412d07e4e01534bc9beea57842d7fa24a/README.md#L1-L8). Research-support library, not the Research family: implements search, page fetching, and extraction for callers.
- **rs_ai** — https://github.com/undivisible/rs_ai — [repository metadata](https://api.github.com/repos/undivisible/rs_ai), [README](https://github.com/undivisible/rs_ai/blob/5e804de564b306682af370105c47f81eec9bdc36/README.md#L1-L16). Verified original, non-archived repository under `undivisible`, not `softwarecorporation`. Included as requested affiliated work; ownership by the TSC organization is not inferred. README labels 0.3.0 unreleased and says dependency examples apply after publication. Feature descriptions are source claims, not independently tested capabilities.

## Research

- **lyceus** — https://lyceus.tsc.hk/ — [README](https://github.com/softwarecorporation/lyceus/blob/ca8b8f0009a50bbb9dae112e4d670604097c0aac/README.md#L1-L14). Exploratory model research, formerly Addie. Planned diffusion, adaptive growth, and learned memory are not presented as completed systems or demonstrated self-improvement.

## Contributions

- **wax** — https://github.com/plyght/wax — [organization fork README](https://github.com/softwarecorporation/wax/blob/5e1a209704d05c646731478f50b8e40357e819dc/README.md#L1-L17). Organization fork archived after development merged upstream. Historical contribution, not a current exclusively owned product. Performance multiples are omitted.

## Exclusions and count

The inventory contains 28 entries, including aurora-lite once. The earlier research inventory has 26 repository-backed entries plus that offering; `rs_ai` adds the 28th entry.

Archived `tk-web`, `tk-desktop`, and `tk-mobile` are not separate products: organization repository descriptions point to clients consolidated into Telekinesis. Upstream forks `zed`, `servo`, `dot`, `record`, and `fx` are not original flagship projects. `.github`, `homebrew-tap`, `ci-recipes`, and the site repository are support repositories. Reportroom remains a Roundhouse example rather than another portfolio entry.
