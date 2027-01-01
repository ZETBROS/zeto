---
name: app-security-hardening
description: >-
  Audits and hardens authentication, object-level authorization, injection sinks, cryptography, secret hygiene, and supply-chain dependencies.
  Use when threat-modeling, fixing OWASP/IDOR/XSS/SQLi/SSRF bugs, rotating leaked credentials, auditing packages, or writing negative security tests.
  Do NOT use when vetting untrusted GitHub repos, HuggingFace models, or internet downloads for malware (untrusted-artifact-safety), running general bug reviews (readonly-code-review), building routine CRUD endpoints (backend-service-craft), or handling normal Git commits (local-git-ops).
license: Apache-2.0
metadata:
  layer: "core"
  version: "1.0.0"
  owner: "zeto-core"
---

# Security and Secrets Hardening

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** assume an authenticated caller is authorized to access a target record (because missing object-level authorization causes IDOR/BOLA privilege escalation); **instead** enforce server-side ownership/role checks on every read, write, and delete endpoint and test with cross-tenant negative cases.
2. **Never** concatenate untrusted input into SQL, shell commands, HTML, or structured logs (because string interpolation enables SQLi, command injection, XSS, and log forging); **instead** use parameterized queries, argv arrays, context-aware output encoding, and sanitized structured logging.
3. **Never** hardcode credentials, fallback tokens, or secret strings in source or tracked config files (because leaked repo secrets are harvested rapidly by automated scanners); **instead** load secrets from environment variables or a secrets manager, exclude dotenv files in `.gitignore`, and rotate any previously committed credential immediately.
4. **Never** install a package name recalled purely from memory (because hallucinated package names expose builds to slopsquatting supply-chain attacks); **instead** verify registry existence, maintainer provenance, download history, and lockfile integrity before adding dependencies.
5. **Never** ship permissive defaults such as wildcard CORS with credentials, MD5/SHA-1 password hashes, debug flags, or raw stack-trace errors (because demo defaults expose production users); **instead** enforce Argon2id/bcrypt hashing, explicit origin allowlists, and generic client error envelopes.
6. **Never** declare a security fix verified from static reading alone (because SAST misses authz and business-logic bypasses); **instead** write negative behavioral tests proving unauthorized and malicious inputs are rejected (`401`/`403`/`400`).

## Routing Boundaries

- **Use when**: Threat modeling, authn/authz (BOLA/IDOR) hardening, injection/XSS/SSRF/CSRF remediation, secret rotation and leak scanning, dependency/CVE audits, or OWASP LLM security isolation.
- **Do NOT use when**: Vetting untrusted external GitHub repos, HuggingFace weights/datasets, or internet downloads for malware (`untrusted-artifact-safety`), general read-only PR/architecture review (`readonly-code-review`), standard backend feature scaffolding (`backend-service-craft`), or routine Git operations (`local-git-ops`).

## Workflow

1. **Map Trust Boundaries**: Enumerate entry points, privilege tiers, sensitive data stores, and untrusted inputs (lightweight STRIDE pass).
2. **Scan Automated Signals**: Run available secret scanners (`gitleaks`/`trufflehog`) and dependency/SAST audits (`cargo audit`, `npm audit`, `pip-audit`, `osv-scanner`, `semgrep`).
3. **Audit High-Risk Sinks**: Inspect object-level authz checks, query/shell/HTML/log sinks, crypto primitives, CORS/cookie flags, and SSRF allowlists.
4. **Remediate & Rotate**: Patch vulnerabilities cleanly and flag any exposed credential for immediate revocation and rotation.
5. **Prove Rejection Behaviorally**: Add and run negative security tests verifying cross-tenant access and injection payloads are blocked.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] Secret scanner (`gitleaks`/`trufflehog`) and dependency audit (`npm audit`/`pip-audit`/`cargo audit`/`osv-scanner`) report zero unresolved high/critical findings.
- [ ] Negative behavioral tests pass proving unauthorized callers and malicious payloads receive `401`/`403`/`400` without leaking internals.
- [ ] Zero hardcoded secrets, wildcard-credential CORS, weak password hashes, or debug flags remain in production config.

## Tool Coverage

- **Free**: `gitleaks`, `trufflehog`, `semgrep` OSS, `trivy`, `osv-scanner`, `pip-audit`, `cargo-audit`, OWASP ZAP.
- **Commercial**: Snyk, GitHub Advanced Security / CodeQL, Burp Suite Pro, 1Password CLI, HashiCorp Vault, AWS Secrets Manager.
