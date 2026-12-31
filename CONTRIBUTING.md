# Contributing to RtMaga

Thank you for your interest in reporting bugs, suggesting improvements, or contributing patches to **RtMaga** (Android ARM64).

RtMaga is licensed under **AGPL-3.0-only** with Section 7 additional terms (see [LICENSE](LICENSE) and [NOTICE](NOTICE)). Review the guidelines and licensing terms below before submitting code, documentation, or assets.

## 1. How You Can Contribute Safely

- **Bug Reports & Diagnostics:** Export a sanitized diagnostic report from Settings or include clean Android reproduction steps (device model, Android version, app version). Never post passwords, session cookies, private keys, or copyrighted scraped HTML dumps/images in issues or pull requests.
- **Code & Documentation Pull Requests:** Keep changes scoped to Android, preserve site-agnostic tests using synthetic fixtures only, and verify formatting, linting, and builds:
  - `cargo fmt --all -- --check`
  - `cargo test -p mangacore`
  - `cargo check --manifest-path src-tauri/Cargo.toml --target aarch64-linux-android`
  - `npm run ui:check` and `npm run ui:build`
  - `node --test ui/tests/*.test.ts`

## 2. Contributor Representations

By submitting a pull request, patch, issue snippet, asset, or documentation change ("Contribution") to RtMaga, You represent and warrant that:

1. **Originality & Authority:** The Contribution is Your own original work (or You hold all necessary rights, permissions, and clearances to submit it), and does not infringe any third-party copyright, trademark, patent, trade secret, or confidentiality obligation.
2. **No Unapproved Third-Party Dependencies:** You have not introduced new third-party libraries, fonts, icons, or assets incompatible with RtMaga's licensing and distribution model without explicitly documenting them.
3. **No Proprietary/Copyrighted Media:** You have not embedded scraped comic images, copyrighted site HTML dumps, private credentials, or signing keys.

## 3. Licensing of Accepted Contributions

RtMaga is distributed under **AGPL-3.0-only** in [LICENSE](LICENSE) with Section 7 additional terms in [NOTICE](NOTICE). Accepted contributions are released under **AGPL-3.0-only**.

By submitting a Contribution for inclusion in RtMaga, You grant to the Copyright Holder (`RtMaga / DUXGVEB`) a **perpetual, irrevocable, worldwide, royalty-free, non-exclusive, transferable, and sublicensable license** to:

- Use, reproduce, modify, adapt, compile, distribute, and display Your Contribution as part of RtMaga under **AGPL-3.0-only** (`LICENSE`) or future revisions of RtMaga's license; and
- Retain credit/attribution for accepted contributions in project commit history or release notes where appropriate.

You retain ownership of Your standalone pre-existing ideas and code created independently outside RtMaga. Submitting a Contribution does not obligate the Copyright Holder to accept, merge, or ship it.
