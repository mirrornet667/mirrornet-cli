# Security

Mirrornet reads public ledger state and executes calls locally. It does not sign or submit
transactions. Mocked authorization exists only in the fork, and `serve` listens on `127.0.0.1` only.
Keep private RPC URLs and keys out of repositories and reports.

Report vulnerabilities privately as described in
[SECURITY.md](https://github.com/mirrornet667/mirrornet-cli/blob/main/SECURITY.md).
