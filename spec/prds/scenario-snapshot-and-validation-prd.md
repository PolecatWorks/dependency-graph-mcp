# PRD: Reference Production Scenarios, Structured Snapshot I/O & Validation

- **Status**: `draft`
- **Owner**: `PolecatWorks`
- **Last Updated**: `2026-12-06`
- **Related Specs**: [11-scenario-snapshot-io-and-validation-spec.md](../specs/11-scenario-snapshot-io-and-validation-spec.md)
- **Canonical Contracts**: [MCP HTTP Interface PRD](./mcp-http-interface-prd.md), [Backend Foundations](../architecture/backend-foundations.md)

> [!NOTE]
> **PRD Scope Rule**: A PRD defines **Why** and **What** (product intent, user journeys, behavioral invariants, and measurable outcomes). It does not contain source code, data schemas, CLI flags, CI/CD definitions, or unit-test checklists.

---

## 1. Problem Statement & Why Now

Dependency Graph MCP now models all six architectural layers (software, deployment, infrastructure, data, processing, and events) and exposes 25 conversational MCP tools, 5 guided prompts, and 4 reference resources. However, operating and validating the service in realistic production-like environments currently has three practical gaps:

1. **No Authoritative Reference Production Scenario**: Operators and contributors lack a realistic, version-controlled multi-environment enterprise scenario (spanning multi-AZ production, non-production, version fragmentation, redundant failover pairs, shared global infrastructure, nightly data/API-enrichment pipelines, and subtle cross-environment leaks) that can be seeded deterministically for local dogfooding, demos, and regression checks.
2. **No Structured Bulk Input/Output & Diff API**: Conversational MCP tools are purposefully fine-grained and token-safe for LLM clients, making them awkward for deterministic full-graph seeding, GitOps snapshots, backups, or automated structural comparison — while exposing raw full-graph dumps inside MCP tools risks overflowing LLM context windows.
3. **No End-to-End LLM-via-MCP Evaluation Loop**: There is no repeatable workflow to turn a golden enterprise scenario into realistic natural-language prompts for an MCP-connected LLM, let the LLM populate the graph conversationally through MCP tools, and then systematically score whether the resulting graph matches both the expected topology *and* the expected blast-radius, SPOF, lineage, and environment-isolation conclusions.

---

## 2. Target Personas & Access

| Persona | Goal / Job-to-be-Done | Role / Permission Boundary |
| :--- | :--- | :--- |
| **Platform / SRE Operator** | Seed realistic multi-environment topologies declaratively, export/backup graph state in JSON or YAML, and diff live graph state against version-controlled reference definitions. | Uses structured Snapshot I/O APIs and local developer workflows. |
| **AI / MCP Quality Engineer** | Generate natural-language persona prompt packs from a reference scenario, feed them to an MCP-connected LLM client, and verify structural fidelity and analytical risk accuracy. | Uses prompt generation, MCP client workflows, and the two-layer validation checker. |
| **Enterprise Architect / Evaluator** | Explore a realistic pre-seeded production enterprise graph conversationally to evaluate blast-radius, common-mode failure, and environment-isolation capabilities. | Interacts via MCP chat client against seeded reference data. |

---

## 3. Core Capabilities & User Journeys

```mermaid
flowchart LR
    Scenario["Reference Environment Scenario\n(Domain-Style YAML + Expected Assertions)"]

    subgraph DeterministicPath["Path A: Deterministic Seeding & GitOps"]
        ImportAPI["Structured Snapshot Import\n(JSON / YAML)"]
    end

    subgraph LlmEvalPath["Path B: LLM-via-MCP Evaluation"]
        PromptPack["Role-Based Prompt Generator\n(App Dev, SRE, Data Eng, Auditor)"]
        LLM["MCP-Connected LLM Client\n(Conversational Authoring)"]
    end

    Graph[("Dependency Graph Service\n(Live Graph Store)")]
    Validator["Two-Layer Scenario Checker\n1. Structural Snapshot Diff\n2. Behavioral Risk Assertions"]
    Scorecard["Actionable Diff &\nPass/Fail Report"]

    Scenario --> ImportAPI --> Graph
    Scenario --> PromptPack --> LLM -->|"MCP Streamable HTTP"| Graph
    Graph -->|"Snapshot Export / Diff & Analysis"| Validator
    Scenario --> Validator
    Validator --> Scorecard
```

### Key Capabilities
- **Domain-Style Reference Environment Scenario**: Maintain a human-readable, domain-oriented YAML scenario representing a realistic multi-environment enterprise platform (**Acme FinOps**: multi-AZ `prod` and single-AZ `dev`) covering:
  - Multiple versioned applications with shared libraries, transitive dependencies, and intentional version fragmentation.
  - Global shared infrastructure (cloud provider, region, global WAF, global DNS) alongside environment-dedicated infrastructure (`prod` vs. `dev` clusters, zones, load balancers, and same-named egress firewalls proving environment isolation).
  - Multi-AZ `prod` redundancy vs. single-AZ SPOFs, plus independent `dev` deployments sharing global components.
  - An enterprise data, API-enrichment, and event pipeline combining scheduled batch exports, shared cross-environment SFTP storage, required internal API bridges, redundant failover API pairs (`redundancy_group`), optional enrichment APIs, `on_success` actions, `on_failure` alert handlers, and a deliberate `prod → dev` misconfiguration for isolation auditing.
  - Declarative **expected analytical assertions** defining required blast-radius, SPOF, lineage, and environment-coupling outcomes.
- **Structured Machine-to-Machine Snapshot I/O**: Provide minimal structured HTTP capabilities alongside MCP supporting both JSON and YAML payloads for:
  - **Lossless Export**: Exporting the live graph (with optional environment/layer/domain scoping) in a canonical, deterministic format for backup, inspection, and diffing.
  - **Transactional Bulk Import**: Accepting either the domain-friendly scenario format or canonical snapshot format to populate the graph atomically (supporting additive upsert or clean-replace seeding).
  - **Structural Diff**: Comparing a submitted scenario or snapshot against the live graph without mutating state, reporting missing nodes, extra nodes, missing edges, extra edges, reversed polarity edges, and attribute mismatches (`environment`, `criticality`, `redundancy_group`, `trigger_condition`).
- **Scenario-to-Prompt Pack Generation**: Deterministically translate any domain-friendly scenario YAML into a staged, multi-turn Markdown prompt pack organized by realistic stakeholder personas (Application Engineer, Platform SRE, Data Engineer, and Reliability/Isolation Auditor) so operators can feed natural-language instructions to an MCP-connected LLM without pasting raw YAML.
- **Two-Layer Scenario Validation & Automated Verification Workflow**: Validate any live server instance against a reference scenario and its expected assertions:
  - **Layer 1 — Structural Graph Diff**: Verifies node, edge, polarity, and attribute parity (with clear categorization of exact mismatches vs. extra/missing items).
  - **Layer 2 — Behavioral / Analytical Assertions**: Executes real MCP analysis queries (`analyze_blast_radius`, `analyze_environment_coupling`, `analyze_spof_risks`, `analyze_lineage`) and verifies that operational risk conclusions match expected truths — essential for grading LLM-authored graphs where minor naming differences may exist even when risk semantics are right.
  - Provide streamlined local developer workflows to seed the reference scenario, generate its prompt pack, and run structural + behavioral validation checks end-to-end.

---

## 4. Product Invariants & UX Edge / Error States

### Behavioral Invariants
- **Transactional Import Atomicity**: Bulk scenario or snapshot imports either commit completely or roll back cleanly on validation failure, never leaving a half-imported graph.
- **Single Canonical Semantics**: Bulk import MUST enforce the exact same canonical key normalization, relation polarity rules, environment-scoped vs. global infrastructure conventions, and domain validation rules as the MCP tools.
- **Deterministic Ordering**: Exported snapshots and structural diff reports are deterministically sorted so repeated exports of unchanged state produce byte-identical diffs in version control.
- **Separation of Machine Bulk I/O from LLM Context**: Full-graph bulk import/export/diff lives on the dedicated structured I/O interface rather than dumping unbounded raw graphs into LLM chat context windows.
- **Non-Destructive Default**: Bulk import defaults to additive idempotent upsert; destructive clean-replace requires explicit opt-in from the caller.

### Edge, Failure & Degraded States
| Scenario | Expected User / Caller Experience |
| :--- | :--- |
| **Malformed YAML or JSON Payload** | Fail fast with an explicit structured client error identifying the syntax or schema issue; no partial writes occur. |
| **Unknown Relation, Layer, or Broken Reference in Scenario** | Reject the entire import transactionally with an actionable message naming the offending alias, node key, or relation. |
| **Empty Live Graph Compared Against Scenario** | Structural diff clearly reports all scenario nodes and edges as missing and fails validation with a non-zero summary. |
| **LLM Uses Slightly Different Names or Extra Nodes** | Structural diff surfaces exact missing/extra keys while Behavioral Assertions independently grade whether outage, SPOF, and isolation answers are accurate. |
| **Reversed Edge Polarity in Live Graph** | Structural diff explicitly highlights reversed edges (e.g., `target → source` instead of `source → target`) so modeling mistakes are immediately obvious. |
| **Database Unavailable** | Snapshot import, export, and diff fail fast with a service-unavailable error rather than returning empty/fabricated snapshots. |

---

## 5. Measurable Success Metrics & Benchmarks

| Metric / Benchmark | Target | How Measured |
| :--- | :--- | :--- |
| **Deterministic Round-Trip Fidelity** | Importing the reference production scenario into an empty graph produces **0 structural diffs** and **100% passing behavioral assertions** | Automated unit, HTTP, and Robot Framework integration suites |
| **Idempotent Re-Import** | Re-importing the same scenario twice produces identical node/edge counts and zero duplicate records | Automated idempotency tests |
| **Prompt Pack Completeness** | Generated multi-turn Markdown prompt pack covers 100% of applications, infrastructure, deployments, pipelines, and audit questions declared in the scenario YAML | Automated prompt-generation verification tests |
| **LLM Evaluation Clarity** | Running the two-layer checker against an intentionally degraded or partially populated graph reports exact missing/extra/mismatched items and failing risk assertions | Automated negative-path checker tests |

---

## 6. Explicit Non-Goals / Out of Scope

- Embedding an LLM API client or vendor API keys inside the Dependency Graph MCP server itself (LLM execution stays in external MCP-compatible clients such as Gemini CLI, Claude, or custom user harnesses).
- Automatic discovery from live cloud provider APIs (AWS/Kubernetes/Terraform runtime scraping remains a separate future ingestion capability).
- General-purpose per-entity REST CRUD/BREAD APIs alongside MCP (structured HTTP endpoints remain strictly scoped to bulk snapshot export, import, and diff).
- Fuzzy AI-based grading inside the backend server (structural diff and analytical assertions remain 100% deterministic).

---

## 7. Risks, Trade-offs & Open Questions

- **Risks & Mitigations**:
  - *Schema drift between domain YAML import and MCP tools*: Mitigation — route domain scenario import through the exact same domain repository functions and canonical key builders used by the MCP tools.
  - *Accidental full-graph wipe via replace import*: Mitigation — require explicit `replace` opt-in rather than replacing by default.
- **Key Trade-offs**:
  - *Domain-friendly scenario YAML vs. flat canonical node/edge dump*: Supporting domain-style YAML for human authoring, seeding, and prompt generation while using canonical node/edge representation for lossless export and structural diff gives the best readability without sacrificing diff precision.
  - *Dedicated Snapshot HTTP endpoints vs. MCP-only*: Adding minimal bulk snapshot endpoints (`export`, `import`, `diff`) slightly expands the HTTP surface beyond `/mcp`, but protects LLM token windows and enables clean `curl`/CI/GitOps automation.
- **Open Questions**:
  - None blocking specification derivation (Hybrid REST Snapshot I/O + CLI/Makefile workflow, domain-style YAML scenario, multi-turn Markdown prompt pack + checker, and Acme FinOps multi-AZ reference environment confirmed).

---

## 8. Cross-Repo Boundaries

| Dependency / Consumer | Direction | Canonical Contract |
| :--- | :--- | :--- |
| **MCP HTTP Interface** | Sibling transport boundary | [MCP HTTP Interface PRD](./mcp-http-interface-prd.md) |
| **Application, Topology, Dataflow & Analysis Domains** | Internal domain engines reused by import & assertions | [Application PRD](./application-dependency-graph-prd.md), [Deployment Topology PRD](./deployment-topology-graph-prd.md), [Enterprise Data PRD](./enterprise-data-flow-dependency-graph-prd.md), [Common-Mode Analysis PRD](./common-mode-failure-analysis-prd.md) |
| **External MCP Clients (Gemini CLI, Claude, etc.)** | Upstream consumer of generated prompt packs | Standard MCP Streamable HTTP |

---

## PRD Quality Gate (Pre-Review Checklist)

- [x] Metadata header (`Status`, `Owner`, `Last Updated`, `Related Specs`) is complete.
- [x] Problem statement, personas, measurable metrics, explicit non-goals, and risks are filled in.
- [x] Contains **zero** source code, structs/interfaces, SQL DDL, CSS/Tailwind classes, CI/CD YAML, or file paths.
- [x] Indexed in [`spec/prds/README.md`](./README.md) with relative Markdown links.
