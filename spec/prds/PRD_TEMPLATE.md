# PRD: <Feature or Capability Title>

- **Status**: `draft` <!-- draft | active | deprecated -->
- **Owner**: `<team or person>`
- **Last Updated**: `YYYY-MM-DD`
- **Related Specs**: `[NN-example-spec.md](../specs/NN-example-spec.md)`
- **Canonical Contracts**: <!-- Link to `spec/architecture/` or canonical owner repo docs; do NOT duplicate schemas here -->

> [!NOTE]
> **PRD Scope Rule**: A PRD defines **Why** and **What** (product intent, user journeys, behavioral invariants, and measurable outcomes). It must **not** contain Rust structs, SQL DDL, TypeScript interfaces, CLI flags, CI/CD YAML, or unit-test checklists — those belong in [`spec/specs/`](../specs/README.md) or [`spec/architecture/`](../architecture/README.md).

---

## 1. Problem Statement & Why Now

<!-- What user, operator, or business pain exists today? What fails or breaks without this capability, and why does solving it matter now? -->

---

## 2. Target Personas & Access

| Persona | Goal / Job-to-be-Done | Role / Permission Boundary |
| :--- | :--- | :--- |
| `<e.g., Platform / SRE Engineer>` | `<Primary job-to-be-done>` | `<e.g., Full graph read/write>` |
| `<e.g., Risk / Architecture Analyst>` | `<Primary job-to-be-done>` | `<e.g., Read & analyze>` |

---

## 3. Core Capabilities & User Journeys

<!-- Describe the high-level capabilities and end-to-end user journeys. Use Mermaid diagrams (`sequenceDiagram`, `flowchart`, or `stateDiagram-v2`) to illustrate lifecycles and multi-actor flows. -->

```mermaid
sequenceDiagram
    actor User
    participant System
    User->>System: Perform action
    System-->>User: Observable product outcome
```

### Key Capabilities
- **Capability 1**: `<Observable user/domain outcome>`
- **Capability 2**: `<Observable user/domain outcome>`

---

## 4. Product Invariants & UX Edge / Error States

### Behavioral Invariants
<!-- Non-negotiable product rules (e.g., idempotent upserts, cycle safety, explicit version identity, zero silent fallback). -->
- **Invariant 1**: `<Rule that must always hold>`

### Edge, Failure & Degraded States
| Scenario | Expected User / Caller Experience |
| :--- | :--- |
| **Empty / First-Run State** | `<Guidance or onboarding shown when no data exists>` |
| **Validation / Conflict Error** | `<Clear feedback and recovery path without data loss>` |
| **Not Found / Unknown Entity** | `<Explicit error response; no silent empty fabrication>` |
| **Upstream Dependency Degraded** | `<Explicit degraded-mode indicator or fail-fast error>` |

---

## 5. Measurable Success Metrics & Benchmarks

<!-- Define concrete, testable product outcomes: accuracy, latency/scale targets, or workflow efficiency KPIs. -->

| Metric / Benchmark | Target | How Measured |
| :--- | :--- | :--- |
| `<e.g., Commonality query accuracy>` | `<e.g., 100% recall on reference topology>` | `<Integration / evaluation suite>` |
| `<e.g., Query latency>` | `<e.g., p95 < 500ms for <= 10k nodes>` | `<Integration / load telemetry>` |

---

## 6. Explicit Non-Goals / Out of Scope

<!-- Clearly state what this PRD deliberately does NOT cover or defers to future phases to prevent scope creep. -->
- `<Explicitly excluded capability or phase>`

---

## 7. Risks, Trade-offs & Open Questions

- **Risks & Mitigations**: `<e.g., stale inventory data, graph cycles, cardinality explosion>`
- **Key Trade-offs**: `<e.g., strict taxonomy vs. extensible node kinds>`
- **Open Questions**:
  - [ ] `<Unresolved product question to settle before moving status to active>`

---

## 8. Cross-Repo Boundaries

<!-- List upstream/downstream repositories and link to the single canonical contract doc. Do NOT copy-paste shared IAM or API schemas across repos. -->

| Dependency / Consumer | Direction | Canonical Contract |
| :--- | :--- | :--- |
| `<e.g., Chat UI / AI Agent Client>` | `Upstream / Downstream` | `<Link to canonical architecture/contract doc>` |

---

## PRD Quality Gate (Pre-Review Checklist)

- [ ] Metadata header (`Status`, `Owner`, `Last Updated`, `Related Specs`) is complete.
- [ ] Problem statement, personas, measurable metrics, explicit non-goals, and risks are filled in.
- [ ] Contains **zero** source code, structs/interfaces, SQL DDL, CSS/Tailwind classes, CI/CD YAML, or file paths.
- [ ] Indexed in [`spec/prds/README.md`](./README.md) with relative Markdown links.
