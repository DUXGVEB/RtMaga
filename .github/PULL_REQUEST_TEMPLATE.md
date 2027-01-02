## Summary

Describe what changed and why.

## Verification

- [ ] `npm run guard:r1:full` passes with zero violations
- [ ] `node --experimental-strip-types --test ui/tests/*.test.ts` passes
- [ ] `npm run ui:check` and `npm run ui:build` pass (if UI changed)
- [ ] `cargo fmt --all -- --check` and `cargo test -p mangacore` pass (if Rust changed)
- [ ] Changes stay strictly Android-only (`arm64-v8a`) with no bundled third-party sources or copyrighted media

## License Confirmation

- [ ] I have read [CONTRIBUTING.md](CONTRIBUTING.md) and agree to license this contribution under `AGPL-3.0-only` with the terms in [NOTICE](NOTICE).
