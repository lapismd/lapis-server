# Container Mod hook launch

The AMD64 qualification on PR #177 failed
`lifecycle_runs_hooks_after_files_reuses_receipts_and_best_effort_is_explicit`:
nine registry cases passed and one failed with pre-exec ETXTBSY (OS error 26).

Hook launch now retries only ETXTBSY before a child is created, at most six
attempts separated by 10 ms. Child wait and exit results are outside the retry
boundary, so accepted hooks cannot be replayed. Other spawn errors fail once.

Omarchy passes the exact original regression, all 21 isolated loader tests and
strict Clippy. Three deterministic cases cover recovery before acceptance,
permanent busy refusal and non-retryable spawn errors. Canonical checks are
being rerun against the complete PR base; hosted qualification remains required.
