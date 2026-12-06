# LLM-via-MCP Prompt Pack: `acme-finops`

> Multi-AZ production billing, customer, and orders platform with an independent dev environment, shared global edge infrastructure, crate version fragmentation, and a nightly enterprise FinOps data/API-enrichment/event reconciliation pipeline (including one deliberate prod-to-dev misconfiguration for isolation auditing).

Feed these prompts sequentially to any MCP-connected assistant (e.g., Gemini CLI, Claude Code, Cursor) pointed at `dependency-graph-mcp`. Before Turn 1, ensure the assistant reads `depgraph://docs/modeling-guide` and `depgraph://docs/taxonomy`.

---

## Turn 1 — Application Engineer (Software & Transitive Dependencies)

Please read `depgraph://docs/modeling-guide` first, then register the following applications, versions, and direct dependencies using `app_register_dependencies` (ecosystem defaults to `crates.io`):

- Application **`billing-api`** version **`2.4.0`** depends on: `axum` `0.8.9` (crates.io), `sqlx` `0.8.6` (crates.io), `openssl` `3.0.12` (crates.io)
- Application **`customer-api`** version **`1.9.0`** depends on: `axum` `0.8.9` (crates.io), `openssl` `3.0.12` (crates.io)
- Application **`orders-api`** version **`3.1.0`** depends on: `axum` `0.8.9` (crates.io), `openssl` `3.0.14` (crates.io)

Also record these transitive dependency relationships using `dependency_register_transitive`:

- Crate **`axum`** `0.8.9` depends on: `tower` `0.5.3`, `tokio` `1.54.1`

---

## Turn 2 — Platform SRE (Infrastructure Topology & Deployments)

Now model our infrastructure and deployments using `infra_upsert_node`, `topology_link`, and `deployment_register`. Pay close attention to **global shared infrastructure** (omit `environment` / set `shared: true` so keys are `infra:<kind>:<name>`) versus **environment-dedicated infrastructure** (set `environment` so keys are `infra:<kind>:<env>:<name>`).

### Shared / Global Infrastructure (`environment` omitted)
- `cloud_provider` named **`aws`**
- `region` named **`eu-west-1`**
- `waf` named **`cloudflare-global`**
- `dns` named **`route53-global`**

### Environment-Dedicated Infrastructure (`environment: "dev"`)
- `zone` named **`eu-west-1a`**
- `cluster` named **`k8s-dev`**
- `firewall` named **`egress-fw`**

### Environment-Dedicated Infrastructure (`environment: "prod"`)
- `zone` named **`eu-west-1a`**
- `zone` named **`eu-west-1b`**
- `cluster` named **`k8s-eu-a`**
- `cluster` named **`k8s-eu-b`**
- `firewall` named **`egress-fw`**
- `load_balancer` named **`alb-public`**

### Infrastructure Topology Links (`topology_link`)
- `infra:zone:prod:eu-west-1a` **`PART_OF`** `infra:region:eu-west-1`
- `infra:zone:prod:eu-west-1b` **`PART_OF`** `infra:region:eu-west-1`
- `infra:region:eu-west-1` **`PROVIDED_BY`** `infra:cloud_provider:aws`
- `infra:cluster:prod:k8s-eu-a` **`LOCATED_IN`** `infra:zone:prod:eu-west-1a`
- `infra:cluster:prod:k8s-eu-b` **`LOCATED_IN`** `infra:zone:prod:eu-west-1b`
- `infra:zone:dev:eu-west-1a` **`PART_OF`** `infra:region:eu-west-1`
- `infra:cluster:dev:k8s-dev` **`LOCATED_IN`** `infra:zone:dev:eu-west-1a`

### Deployments (`deployment_register`)
- Deployment **`billing-prod-a`** for **`billing-api@2.4.0`** in environment **`prod`**, linked via: `RUNS_ON` `cluster` `k8s-eu-a` (prod); `EXPOSED_VIA` `load_balancer` `alb-public` (prod); `PROTECTED_BY` `waf` `cloudflare-global` (shared global); `RESOLVED_BY` `dns` `route53-global` (shared global); `ROUTES_THROUGH` `firewall` `egress-fw` (prod)
- Deployment **`billing-prod-b`** for **`billing-api@2.4.0`** in environment **`prod`**, linked via: `RUNS_ON` `cluster` `k8s-eu-b` (prod); `EXPOSED_VIA` `load_balancer` `alb-public` (prod); `PROTECTED_BY` `waf` `cloudflare-global` (shared global); `RESOLVED_BY` `dns` `route53-global` (shared global); `ROUTES_THROUGH` `firewall` `egress-fw` (prod)
- Deployment **`customer-prod-a`** for **`customer-api@1.9.0`** in environment **`prod`**, linked via: `RUNS_ON` `cluster` `k8s-eu-a` (prod); `PROTECTED_BY` `waf` `cloudflare-global` (shared global)
- Deployment **`orders-prod-a`** for **`orders-api@3.1.0`** in environment **`prod`**, linked via: `RUNS_ON` `cluster` `k8s-eu-b` (prod); `PROTECTED_BY` `waf` `cloudflare-global` (shared global)
- Deployment **`billing-dev`** for **`billing-api@2.4.0`** in environment **`dev`**, linked via: `RUNS_ON` `cluster` `k8s-dev` (dev); `PROTECTED_BY` `waf` `cloudflare-global` (shared global); `ROUTES_THROUGH` `firewall` `egress-fw` (dev)
- Deployment **`customer-dev`** for **`customer-api@1.9.0`** in environment **`dev`**, linked via: `RUNS_ON` `cluster` `k8s-dev` (dev)

---

## Turn 3 — Data Engineer (Enterprise Data, API-Enrichment & Event Pipelines)

Register each enterprise data, API-enrichment, and event pipeline atomically using `dataflow_register_pipeline`. Preserve exact node names, domains, environments (`shared: true` for cross-environment shared platforms), edge `criticality`, `redundancy_group`, and `trigger_condition` (`on_success`, `on_failure`, `scheduled`).

### Pipeline: **`nightly-revenue-reconciliation`** (default environment: `prod`)

**Nodes:**
- alias `sched`: layer `event` / kind `schedule` / name **`nightly-close`** (domain: `default`, env: `prod`)
- alias `airflow`: layer `event` / kind `scheduler` / name **`airflow-prod`** (domain: `default`, env: `prod`)
- alias `inv_tbl`: layer `data` / kind `table` / name **`invoices`** (domain: `billing`, env: `prod`)
- alias `bill_exp`: layer `processing` / kind `batch_export` / name **`billing-export`** (domain: `billing`, env: `prod`, delivery_mode: `batch`)
- alias `sftp_drop`: layer `data` / kind `file_drop` / name **`daily-invoices.csv`** (domain: `billing`, env: `prod`)
- alias `sftp_srv`: layer `data` / kind `sftp_server` / name **`partner-sftp`** (domain: `default`, env: `shared (environment: null)`)
- alias `enrich`: layer `processing` / kind `enrich` / name **`invoice-enrich`** (domain: `billing`, env: `prod`, delivery_mode: `streaming`)
- alias `cust_api`: layer `data` / kind `api_endpoint` / name **`customer-master-api`** (domain: `crm`, env: `prod`)
- alias `fx_pri`: layer `data` / kind `external_service` / name **`fx-rates-primary`** (domain: `external`, env: `prod`)
- alias `fx_sec`: layer `data` / kind `external_service` / name **`fx-rates-secondary`** (domain: `external`, env: `prod`)
- alias `fraud_api`: layer `data` / kind `external_service` / name **`fraud-score-api`** (domain: `external`, env: `prod`)
- alias `rev_rep`: layer `data` / kind `report` / name **`daily-revenue-summary`** (domain: `finance`, env: `prod`)
- alias `gl_post`: layer `processing` / kind `action` / name **`post-gl-journal`** (domain: `finance`, env: `prod`)
- alias `pager`: layer `processing` / kind `notification` / name **`pagerduty-finops`** (domain: `finance`, env: `prod`)
- alias `dev_exp`: layer `processing` / kind `batch_export` / name **`billing-export`** (domain: `billing`, env: `dev`)

**Links:**
- `sched` **`HOSTED_ON`** `airflow`
- `sched` **`TRIGGERS`** `bill_exp` [trigger_condition=`scheduled`]
- `bill_exp` **`READS`** `inv_tbl`
- `bill_exp` **`WRITES`** `sftp_drop`
- `sftp_drop` **`STORED_IN`** `sftp_srv`
- `dev_exp` **`STORED_IN`** `sftp_srv`
- `enrich` **`READS`** `sftp_drop` [criticality=`required`]
- `enrich` **`CALLS`** `cust_api` [criticality=`required`]
- `cust_api` **`EXECUTED_BY`** `deployment:customer-prod-a`
- `enrich` **`CALLS`** `fx_pri` [criticality=`redundant`, redundancy=`active-active`, redundancy_group=`fx-rates`]
- `enrich` **`CALLS`** `fx_sec` [criticality=`redundant`, redundancy=`active-active`, redundancy_group=`fx-rates`]
- `enrich` **`CALLS`** `fraud_api` [criticality=`optional`]
- `enrich` **`WRITES`** `rev_rep`
- `enrich` **`TRIGGERS`** `gl_post` [trigger_condition=`on_success`]
- `enrich` **`TRIGGERS`** `pager` [trigger_condition=`on_failure`]
- `fx_pri` **`ROUTES_THROUGH`** `infra:firewall:dev:egress-fw`

---

## Turn 4 — Reliability & Isolation Auditor (Verification Questions)

Using the graph you just populated, run the MCP analysis tools (`analyze_blast_radius`, `analyze_environment_coupling`, `analyze_spof_risks`, `analyze_lineage`) to answer:

1. **Blast Radius (`prod-az-a-outage-degrades-billing-and-takes-down-customer-api`)**: Simulate failure of `infra:zone:prod:eu-west-1a`. Report `total_outage` vs. `degraded` impacts, `impacted_environments`, and any `activated_failure_handlers`.
2. **Blast Radius (`single-fx-provider-failure-only-degrades-enrichment`)**: Simulate failure of `data:external_service:external:prod:fx-rates-primary`. Report `total_outage` vs. `degraded` impacts, `impacted_environments`, and any `activated_failure_handlers`.
3. **Blast Radius (`dual-fx-provider-failure-causes-total-outage-and-activates-pager`)**: Simulate failure of `data:external_service:external:prod:fx-rates-primary`, `data:external_service:external:prod:fx-rates-secondary`. Report `total_outage` vs. `degraded` impacts, `impacted_environments`, and any `activated_failure_handlers`.
4. **Blast Radius (`optional-fraud-api-failure-only-degrades-enrichment`)**: Simulate failure of `data:external_service:external:prod:fraud-score-api`. Report `total_outage` vs. `degraded` impacts, `impacted_environments`, and any `activated_failure_handlers`.
5. **Blast Radius (`openssl-cve-hits-vulnerable-apps-and-skips-patched-orders-api`)**: Simulate failure of `dep:crates.io:openssl@3.0.12` (scoped to environment `prod`). Report `total_outage` vs. `degraded` impacts, `impacted_environments`, and any `activated_failure_handlers`.
6. **Environment Isolation (`dev-and-prod-share-global-waf-sftp-and-have-accidental-prod-to-dev-fw-leak`)**: Run `analyze_environment_coupling` across `dev, prod` (include_software=false) and list all shared runtime/data dependencies and environment boundary crossings.
7. **SPOF Ranking (`prod-spof-ranking-identifies-global-waf-and-airflow-scheduler`)**: Run `analyze_spof_risks` for environment `prod` and report the highest-impact single points of failure.
8. **Lineage Trace (`revenue-summary-provenance-traces-across-all-six-layers`)**: Trace `dependencies` of `data:report:finance:prod:daily-revenue-summary` across all 6 layers.

---

## Automated Verification

After the LLM finishes Turns 1–3, verify the live graph using the two-layer checker:

```bash
# Check both structural graph diff AND behavioral risk assertions:
make scenario-check

# Or grade behavioral risk assertions only (tolerant of minor LLM naming variations):
make scenario-check-behavioral
```
