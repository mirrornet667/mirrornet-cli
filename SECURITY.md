# Security policy

Mirrornet only reads public ledger state and executes calls locally. It never signs or submits
transactions, and `--as` impersonation exists only inside the local fork.

Report vulnerabilities privately through GitHub's "Report a vulnerability" (Security advisories)
on this repository. Please do not open public issues for security problems. Never include
private keys, seed phrases or private RPC credentials in reports.

Use testnet and local networks for experiments. Mainnet is used strictly read-only.
