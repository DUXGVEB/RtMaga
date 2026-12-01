# RtMaga v4.0.0 — Design Doc & 4-Wave Execution Plan

## 1. Approved Decisions
- **Working Tree:** Preserve and audit existing uncommitted changes (local safety snapshot at `backup/pre-v4-swarm`).
- **Release Target:** Bump `3.3.2` -> `4.0.0`, verify 100% pass across all checks, build Windows + Android verification packages, commit and push `origin main` (no git tag or GitHub Release), then delete only the installers built in that run.
- **Brand-Agnostic UI:** Zero upstream app/ecosystem names anywhere in UI, including `.tachibk` backup labels (`External Backup (.tachibk)` / `Bản sao lưu ngoài (.tachibk)`).
- **Swarm Execution:** 4 Waves with strictly disjoint file ownership, barrier verification, and local `wip: wave X` checkpoint commits (excluding `.ai-handoff.md` and `.gemini_agent/`).
- **Language Barrier:** Caveman Vietnamese for orchestrator/worker progress reports only; standard formal/neutral register for UI microcopy, i18n (`vi`/`en`), code/comments, and git commit messages.

## 2. 8-Phase Technical Design
- **Phase 1 (Core):** Settings sub-view refactor with scannable microcopy & standardized rows; PC real-time responsive window (`340x480` min, `3:1` max portrait) + rigid scroll anchoring; explicit `free` / `wait-free` / `locked/paid` chapter access badges & filters.
- **Phase 2 (Extended):** Brand-agnostic unified extension/repo import UI; Android `IMPORTANCE_LOW` silent reading progress notification + OEM Island/Live Pill + `Continue Reading`/`Next Chapter` (>95%) & OS-adaptive `Open Pop-up` + Privacy Mode; Manga Flex Share Card (anti-crop ~1/3 `Rt-Maga` logo beneath title, typography-only scaling, dynamic 150–200 char note cap, binary drop-shadow preset, `4:5`/`9:16`, 720p–4K + chromatic aberration, Radiant-only 360p/480p GIF).
- **Phase 3 (Data & Adapters):** Magic-byte/archive/extension/schema fingerprinting routed to 5 sandboxes (`JVM/DEX`, `WASM`, `JS/TS`, `Lua`, `HTTP Manifest`) via `SourceProvider`; 26 official Japanese portals (GigaViewer, Comici+, standalone portals) with access-state parsing, age ratings, tile descrambling, and zero copyrighted work URLs/IDs.
- **Phase 4 (Motion):** Desktop animation parity, smooth vertical/horizontal reader scrolling (wheel + arrows), continuous smoothstep dim-mode interpolation, iOS-style spring FLIP morph on Flex Card (`transform`/`opacity` only), 3D tilt (gyro/cursor) + glare + RGB aberration + live Radiant loop.
- **Phase 5 (Performance):** Lazy-loaded extension runtime pool with periodic idle reaper + temp cleanup; resize anti-thrash; off-main-thread rendering/GIF encoding with immediate bitmap/canvas/buffer disposal; synchronous cache attribution fix.
- **Phase 6 (Network):** Bounded per-source concurrency, per-adapter `Referer`/`User-Agent`, HTTP 429 exponential backoff, in-flight request deduplication, automatic cancellation on navigation/unmount.
- **Phase 7 (Fixes):** End-to-end `Sources > Filter by Tag` fix (empty-genre handling, query routing, reset re-fetch, key sync); 100% `vi`/`en` i18n purity & standard register.
- **Phase 8 (Cleanup & Release):** Remove dead code, unused imports, `.gemini_agent/`, `.ai-handoff.md` (strictly preserve all `skills/` & `SKILL.md`); bump `4.0.0`; full verify + Windows/Android build + push `origin main` + delete built installers.

## 3. 4-Wave Swarm Plan
- **Wave 1 (Phases 1–3 + Baseline Fixes):** `w1-ui-core`, `w1-ext-android`, `w1-flex-cache`, `w1-data-jp`, `verifier` -> Barrier 1 (`svelte-check`, `node --test`, `cargo test --workspace`, `git-guard.ps1`) -> `wip: wave 1`.
- **Wave 2 (Phase 4 Motion):** `w2-reader-motion`, `w2-flex-motion`, `verifier` -> Barrier 2 (`svelte-check`, `node --test`, `vite build`, `git-guard.ps1`) -> `wip: wave 2`.
- **Wave 3 (Phases 5–6 + Tag Filter):** `w3-perf-lifecycle`, `w3-network`, `w3-tag-filter`, `verifier` -> Barrier 3 (`svelte-check`, `node --test`, `cargo test --workspace`, `cargo clippy`, `git-guard.ps1`) -> `wip: wave 3`.
- **Wave 4 (Sequential):** `w4-finalizer` (Phase 7.2 i18n -> Phase 8 cleanup -> `4.0.0` bump -> full verify -> Windows + Android builds -> `git push origin main` -> delete built installers).
