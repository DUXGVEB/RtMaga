# Security Policy

## Supported Versions

Security fixes are released for the latest public `arm64-v8a` Android release on [GitHub Releases](https://github.com/DUXGVEB/RtMaga/releases).

| Version | Supported |
| --- | --- |
| `1.1.x` | Yes |
| `< 1.1.0` | No |

## Reporting a Vulnerability

Do not open a public GitHub issue for security or privacy vulnerabilities.

Use [GitHub Private Security Advisories](https://github.com/DUXGVEB/RtMaga/security/advisories/new) to report:

- SSRF or local/private network bypasses
- Fail-closed proxy or DNS-over-HTTPS traffic leaks
- WebView session cookie, token, or credential exposure in logs, backups, QR codes, or diagnostic exports
- Encrypted local Wi-Fi Sync pairing or transport weaknesses
- Archive extraction path traversal (`.cbz`, `.cbr`, `.cb7`, `.cbt`, `.epub`, `.pdf`)
- In-app APK updater signature or verification issues

Include reproduction steps, affected Android version, RtMaga version, and sanitized logs without real credentials or copyrighted content.

## Security Design Guarantees

- Zero cloud accounts, telemetry, or bundled third-party source repositories
- Private/local network SSRF filtering and fail-closed proxy enforcement
- Sensitive URL query parameters, cookies, and tokens redacted from diagnostics
- Signed `arm64-v8a` release APKs published exclusively through [GitHub Releases](https://github.com/DUXGVEB/RtMaga/releases)
