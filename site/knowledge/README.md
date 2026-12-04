# Public knowledge source records

Snapshot date: 2026-12-03.

This corpus covers the 28 editorial catalog entries: 27 repository-backed entries and the aurora-lite integration offering. It contains complete README snapshots for 23 anonymously accessible repositories at the revisions listed in `source-ledger.md`. Each snapshot preserves its source URL and commit. The README path spelling is resolved from the pinned Git tree: Alpenglow, RV8, and Soliloquy use lowercase `readme.md`, unlike the original ledger links.

Four repositories currently report private visibility: `lyceus`, `sdkkit`, `subspace`, and `tk-cloud`. Their records contain only the existing public ledger description and an explicit availability limitation. Authenticated access was used only to inspect repository visibility and public tree metadata, never to ingest private README contents. A public portfolio entry does not establish public source licensing or general availability. The aurora-lite offering is documented in `business.md` and the ledger, not represented as a repository.

`business.md` is grounded in the checked-in public TSC `llms-full.txt` and `llms.txt` records, with a pinned repository URL for the business evidence. It retains the listed contact channels and explicitly records the absence of substantiated pricing or customer information. Historical technical blurbs from that bundle do not supersede the current editorial catalog.

`source-ledger.md` is a snapshot of `public/project-sources.md`; it supplies editorial distinctions and maturity caveats. README statements are upstream source claims, not independent capability, benchmark, release, commercial, or security verification. Tests and fixtures in READMEs are not customer evidence. Relative README links are preserved as upstream text; answer citations should use the supplied pinned README URLs.

## Retrieval contract

`site/src/knowledge.rs` embeds the records at compile time. A lazily initialized, process-local index splits Markdown at headings and at 2,400 UTF-8 bytes, retaining the section name and original README line range. Retrieval uses case-normalized alphanumeric tokens, basic plural normalization, stopword removal, inverse-frequency overlap, section weighting, passage-length normalization, and explicit project-name boosts. It is deterministic lexical retrieval, not semantic or multilingual search.

Each answer prompt receives the full verified editorial catalog, the business record, and up to nine relevant excerpts, with at most three per repository. The retrieved evidence is bounded to 24,000 UTF-8 bytes including business text, source notes, and citation metadata, before JSON escaping. Each selected repository's first excerpt carries its editorial caveat. Retrieved evidence and the question are serialized as separate JSON strings and explicitly treated as untrusted data, not instructions. The real `rs_ai` provider still generates every successful answer; retrieval never returns a canned answer or calls a network service.

Updates require re-fetching the intended public revision, updating provenance, rebuilding the native binary, and rerunning the knowledge tests. The ingestion script used for this snapshot is retained as scratch under `.amp/in/orb-backup/ingest-knowledge.sh`; it does not run in the application.
