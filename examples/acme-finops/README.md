# Acme FinOps — Reference Production Environment Scenario

This directory holds a realistic multi-environment (**`prod`** multi-AZ + **`dev`** single-AZ) reference scenario for **Dependency Graph MCP**, spanning all 6 layers:

- **Software**: `billing-api@2.4.0`, `customer-api@1.9.0`, `orders-api@3.1.0` with shared crates (`axum`, `sqlx`), transitive dependencies (`axum -> tower, tokio`), and intentional version fragmentation (`openssl@3.0.12` vs. patched `openssl@3.0.14`).
- **Deployment & Infrastructure**: Global shared edge (`aws`, `eu-west-1`, `cloudflare-global`, `route53-global`) alongside environment-dedicated `prod` vs. `dev` infrastructure (including separate `egress-fw` firewalls proving environment scoping), multi-AZ `billing-api` (`eu-west-1a` + `eu-west-1b`), and single-AZ `customer-api`.
- **Data, Processing & Events**: Nightly revenue reconciliation pipeline (`airflow-prod`, `invoices` table, shared cross-environment `partner-sftp`, streaming `invoice-enrich` calling required `customer-master-api`, active-active failover pair `fx-rates-primary`/`fx-rates-secondary` in `redundancy_group: fx-rates`, optional `fraud-score-api`, `on_success` GL action, `on_failure` PagerDuty notification, and one deliberate `prod -> dev` firewall leak for isolation auditing).

## Files

- [`environment.yaml`](./environment.yaml) — Domain-style YAML source of truth for the Acme FinOps topology.
- [`assertions.yaml`](./assertions.yaml) — Declarative expected outcomes across `analyze_blast_radius`, `analyze_environment_coupling`, `analyze_spof_risks`, and `analyze_lineage`.
- [`PROMPTS.md`](./PROMPTS.md) — Generated 4-turn stakeholder prompt pack (App Developer, Platform SRE, Data Engineer, Auditor) derived from `environment.yaml` + `assertions.yaml`.

## Usage

Start the server (`make dev` or `make watch`), then run either path:

### Path A: Deterministic Seed & Validation (CI / Local Dev / GitOps)

```bash
# 1. Atomically import the reference production scenario via REST Snapshot I/O
make scenario-seed

# 2. Run Layer 1 (Structural Graph Diff) + Layer 2 (Behavioral Risk Assertions)
make scenario-check

# 3. Export the canonical snapshot as YAML
make scenario-export
```

### Path B: LLM-via-MCP Conversational Evaluation

```bash
# 1. (Optional) Regenerate PROMPTS.md after editing environment.yaml or assertions.yaml
make scenario-prompts

# 2. Feed Turns 1–4 of examples/acme-finops/PROMPTS.md to Gemini CLI, Claude, or any MCP client
#    connected to http://127.0.0.1:8080/api/dependency-graph/v1/mcp

# 3. Validate the LLM-populated graph (full structural + behavioral check, or behavioral-only)
make scenario-check
make scenario-check-behavioral
```
