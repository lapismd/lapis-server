# Hosted browser runner qualification

Run 48894596956, job 150370050082 failed before executing renderer checks.
`pnpm exec playwright install --with-deps chromium` exited 100 because the
Ubuntu 26.04 runner carried a Microsoft apt source returning HTTP 403.
The renderer job now selects Ubuntu 24.04 explicitly. Browser installation,
all renderer checks, and aggregate admission remain unchanged.

The original failing boundary is hosted package installation; a local macOS
pass cannot qualify it. The repaired hosted installation and complete selected
CI gates must pass before merge. No application runtime behavior changes.
