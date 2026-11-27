# Security

The first release is 0.1.0. The reference execution platform is Linux. Read docs/security.md before running agents or repositories you do not trust. Host mode explicitly grants code the invoking user's privileges; it is not a sandbox. Docker controls reduce risk but do not establish safety against a hostile kernel/daemon or all resource exhaustion.

Do not post credentials, private provider endpoints, authentication stores, proprietary task content or unredacted logs in a public report. Use the repository's GitHub private vulnerability reporting route when it is available. If the repository does not offer that route, open a minimal public issue asking for a private reporting channel without disclosing exploit details or sensitive evidence. No private email address or response-time guarantee is advertised.

Include affected version, execution policy, reproduction conditions, expected/observed behavior and a minimal credential-free example. Distinguish a containment bypass from the documented permissions of trusted host mode. Report artifact-integrity and credential-persistence issues even when ordinary agent execution succeeds.
