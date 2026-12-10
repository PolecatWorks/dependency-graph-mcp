# Research Notes

This directory stores exploratory technical evaluations, benchmarks, and trade-off analyses that inform [PRDs](../prds/README.md) and [Architecture documents](../architecture/README.md).

## Index of Research Documents

| Document | Scope |
| :--- | :--- |
| [postgres-graph-plugins-vs-in-memory-rust.md](./postgres-graph-plugins-vs-in-memory-rust.md) | Evaluates PostgreSQL graph plugins (Apache AGE, pgRouting, native SQL/PGQ) against the current relational + in-memory Rust `GraphSnapshot` architecture, and sketches `petgraph` + snapshot-caching extensions for higher-complexity graph queries. |
