# Security Policy

## Reporting a vulnerability

Do not open a public issue for security problems. Report them privately through GitHub's private
vulnerability reporting on this repository (Security tab -> Report a vulnerability). Include reproduction
steps and affected paths; do not attach real credentials.

## Secrets

- Never commit secrets, tokens, `.env` files, or machine paths (L15, L17). Tracked files are scanned by the
  gate once the scanner lands in T003.
- If a secret is leaked, treat it as burned: rotate it immediately. Never force-push `main` to erase it.
- Credentials for external agent CLIs stay in each CLI's own store; the app discovers them through `PATH` and
  the CLI's own commands and never hard-codes credential paths.

## Supported versions

Only the `main` branch is supported. There are no releases yet.
