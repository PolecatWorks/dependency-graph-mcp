# Unified Robot Framework Testing: API, UI (`robotframework-browser`) & Provider-Agnostic LLM MCP Evaluation

## Overview

This document defines the unified **Robot Framework** test and evaluation architecture for **Dependency Graph MCP**. All automated end-to-end verification—deterministic backend API/MCP integration tests, standalone Graph Viewer UI browser tests, and opt-in conversational LLM MCP tool-pickup evaluations—shares one test runner (`integration-tests/`), one report format (`log.html` / `report.html`), and composable keyword libraries, while keeping CI strictly deterministic and lightweight via **tag-based filtering** and **isolated dependency tiers**.

---

## Architecture & Execution Topology

```mermaid
flowchart TD
    subgraph Suite["integration-tests/tests/ (Unified Robot Suite)"]
        API["Suites 01–07\nTags: api, ci\n(Deterministic HTTP, HaMS, MCP, Snapshot)"]
        UI["UI Suites\nTags: ui\n(robotframework-browser / Playwright)"]
        LLM["LLM Eval Suites\nTags: llm, opt-in\n(Optional: llm-judge)"]
    end

    subgraph Runners["Execution Surfaces & Tag Filters"]
        K8s["Garden K8s CI (run-tests.sh)\n--include ci --exclude llm --exclude ui\nrequirements.txt only (python:3.12-slim)"]
        LocalAPI["make test-robot\n--exclude llm --exclude ui"]
        LocalUI["make test-robot-ui\n--include ui\nrequirements-ui.txt"]
        LocalLLM["make test-robot-llm\n--include llm\nrequirements-llm.txt + LLM_MODEL"]
    end

    subgraph Targets["Systems Under Test"]
        Backend["Dependency Graph Backend\n(:8080 MCP/API, :8079 HaMS)"]
        Viewer["Standalone Graph Viewer UI\n(ui/ via local proxy)"]
        Provider["Provider-Agnostic LLM API\n(litellm: Gemini / Claude / OpenAI / Ollama)"]
    end

    K8s --> API
    LocalAPI --> API
    LocalUI --> UI
    LocalLLM --> LLM

    API -->|"DependencyGraphApiLibrary"| Backend
    UI -->|"Snapshot Setup (API)"| Backend
    UI -->|"Browser Keywords"| Viewer
    Viewer -->|"Same-Origin Proxy"| Backend
    LLM -->|"McpLlmAgentLibrary\n(MCP Streamable HTTP)"| Backend
    LLM -->|"Chat + Tool Calling\n(+ Optional Judge)"| Provider
```

---

## Tag Taxonomy & Selective Execution Contract

Every Robot suite and test case declares explicit tags so CI and local workflows can filter deterministically without duplicating test harnesses.

| Tag | Meaning | Determinism | Default CI / Merge Queue | Activation |
| :--- | :--- | :--- | :--- | :--- |
| `api` | Backend HTTP, HaMS, MCP JSON-RPC, and Snapshot I/O tests | 100% deterministic | **Included** | Default (`make test-robot`, `run-tests.sh`) |
| `ci` | Gate-eligible suites safe to run in ephemeral K8s `python:3.12-slim` pods | 100% deterministic | **Included** (`--include ci`) | Default (`run-tests.sh`) |
| `ui` | Graph Viewer UI end-to-end browser tests via `robotframework-browser` | Deterministic | **Excluded** from K8s pod (opt-in local / optional `ubuntu-latest` job) | `make test-robot-ui` or `ROBOT_ARGS="--include ui"` |
| `llm` | Live LLM conversational MCP tool-pickup, design loading, and analysis tests | Non-deterministic | **Always Excluded** (`--exclude llm`) | `make test-robot-llm` with `LLM_MODEL` + provider credentials |
| `llm-judge` | Optional LLM-as-a-judge rubric grading on natural-language analysis answers | Non-deterministic | **Always Excluded** | Enabled explicitly via `--variable LLM_JUDGE:true` (or `--include llm-judge`) |

### Filtering & Flag Rules
- **Fail-Safe CI Exclusion**: `integration-tests/run-tests.sh` (used by Garden in [ci-cd-container-integration.md](./ci-cd-container-integration.md)) MUST pass `--include ci --exclude llm --exclude ui` so adding UI or LLM suites can never accidentally destabilize or bloat merge-queue runs.
- **Local Default Safety**: `integration-tests/run-tests-local.sh` defaults to `--exclude llm --exclude ui` unless overridden via explicit Make targets or `ROBOT_ARGS`.
- **Fail-Fast Opt-In Checks**: Running `llm` tests without required runtime configuration (`LLM_MODEL`, provider credentials) fails fast in suite setup with a clear actionable message rather than silently skipping or hanging.

---

## UI Testing Architecture (`robotframework-browser`)

UI end-to-end verification is authored in native `.robot` syntax using **`robotframework-browser`** (the official Robot Framework Browser library backed by Playwright):

- **Pure Robot Authoring**: Test cases use native Robot keywords (`New Browser`, `New Page`, `Click`, `Fill Text`, `Get Text`, `Wait For Elements State`) with built-in Playwright auto-waiting for Svelte reactivity and async snapshot loading—avoiding a separate JS/TS E2E framework.
- **Shared API Seeding**: UI suites import both `Browser` and `DependencyGraphApiLibrary`, using `Snapshot Import` to seed deterministic topologies (empty graph, small scenario, or reference topology) and clean up in `[Teardown]` without manual UI setup steps.
- **Resilient Selectors for Svelte + Cytoscape**:
  - Interactive UI controls (toolbar refresh, layout toggle, layer/environment/domain filters, search box, empty/error overlays, node/edge counters, and inspector panel) expose stable `data-testid` attributes.
  - Because Cytoscape renders nodes/edges onto an HTML `<canvas>`, Robot UI tests verify canvas rendering, filter-driven count changes, layout switching, and node selection via the UI's built-in search/focus flow (or a read-only DOM/test hook) rather than brittle pixel coordinates.
- **Rich Diagnostics**: Failure screenshots and optional traces are embedded directly into Robot's `log.html`.

---

## Provider-Agnostic LLM MCP Evaluation Architecture

To verify that real LLMs discover MCP tools/prompts/resources, load infrastructure/data designs conversationally, and perform accurate dependency/risk analysis, the test suite introduces a Python keyword library (`McpLlmAgentLibrary`) alongside `DependencyGraphApiLibrary`.

```mermaid
sequenceDiagram
    participant Robot as Robot Test Case (Tag: llm)
    participant Agent as McpLlmAgentLibrary (Python)
    participant MCP as Dependency Graph MCP Server (:8080)
    participant LLM as Provider-Agnostic LLM (litellm)
    participant API as DependencyGraphApiLibrary

    Robot->>Agent: Start MCP Conversation (optional MCP prompt / resource)
    Agent->>MCP: initialize + tools/list (+ prompts/get / resources/read)
    MCP-->>Agent: Live tool schemas, prompts & resources

    loop Multi-turn tool-calling loop (bounded max_turns)
        Agent->>LLM: Conversation history + MCP tool definitions
        LLM-->>Agent: Tool call request(s) OR final natural-language answer
        opt Tool calls requested
            Agent->>MCP: tools/call (name, arguments)
            MCP-->>Agent: Tool result / structured error
            Agent->>Agent: Record tool trace (name, args, isError, latency)
        end
    end

    Agent-->>Robot: ConversationResult (final_text, tool_trace, token_usage)
    Robot->>Robot: Layer 1: Assert MCP tool pickup & protocol hygiene
    Robot->>API: Layer 2: Deterministic Snapshot Diff / Behavioral MCP analysis
    API-->>Robot: Objective graph & risk ground truth
    opt LLM_JUDGE == true
        Robot->>Agent: Layer 3 (Optional): Judge final_text against rubric
        Agent->>LLM: Judge prompt (rubric + tool outputs + final_text)
        LLM-->>Robot: Structured pass/fail verdict + rationale (logged to log.html)
    end
```

### Key Design Decisions
1. **Provider-Agnostic Driver (`mcp` + `litellm`)**:
   - Uses the official Python `mcp` Streamable HTTP client to discover real live server capabilities (`tools/list`, `prompts/list`, `prompts/get`, `resources/read`) and execute `tools/call`.
   - Uses `litellm` so the exact same `.robot` suite can evaluate Gemini, Claude, OpenAI, or local Ollama models simply by changing `LLM_MODEL` and the corresponding provider API key environment variable.
   - Records every turn, tool invocation, argument payload, error flag, and final response into Robot's `log.html` for full auditability.
2. **Three-Layer Grading Model**:
   - **Layer 1 — Tool Pickup & Protocol Hygiene (Deterministic)**: Verifies that the LLM selected expected MCP tools (e.g., `infra_upsert_node`, `deployment_register`, `dataflow_register_pipeline`, `analyze_blast_radius`, `analyze_environment_coupling`) and stayed within acceptable tool-error / turn budgets.
   - **Layer 2 — Graph State & Risk Truth (Deterministic)**: After conversational design loading, Robot queries the live backend deterministically via `DependencyGraphApiLibrary` (e.g., `analyze_blast_radius`, `analyze_environment_coupling`, `analyze_spof_risks`, `analyze_lineage`, and/or `Snapshot Diff`) to verify operational risk semantics even if entity names vary slightly.
   - **Layer 3 — Final Answer Quality (Deterministic Facts + Optional LLM-as-Judge)**:
     - By default, asserts deterministic canonical facts in the LLM's final analysis response.
     - Optionally, when `LLM_JUDGE=true` is explicitly passed, invokes a structured rubric judge (`Judge Response Against Rubric`) using `LLM_JUDGE_MODEL` (defaulting to `LLM_MODEL`) to grade grounding (no hallucinated services/causes), completeness, and clarity.
3. **Phased Scenario Rollout**:
   - **Phase 1 (Initial Minimal Scope)**: A compact, fast, low-token fixture covering one infrastructure slice + one data pipeline for conversational loading, followed by conversational blast-radius / isolation analysis.
   - **Phase 2 (Expansion — user-confirmed after Phase 1 passes)**: Expand to multi-turn evaluation of the full [Acme FinOps](../../examples/acme-finops/README.md) reference scenario and broader prompt/resource pickup suites.

---

## Dependency Isolation & Security Boundaries

| Requirements File | Contents | Used By |
| :--- | :--- | :--- |
| `integration-tests/requirements.txt` | `robotframework`, `robotframework-requests`, `requests` (pure Python, zero native/Node deps) | K8s Garden runner (`run-tests.sh`), local default (`make test-robot`) |
| `integration-tests/requirements-ui.txt` | `-r requirements.txt` + `robotframework-browser` (+ Node / Playwright browser init) | Local UI Robot suite (`make test-robot-ui`) |
| `integration-tests/requirements-llm.txt` | `-r requirements.txt` + `mcp`, `litellm` | Local / opt-in LLM Robot suite (`make test-robot-llm`) |

- **No Backend Coupling**: LLM API keys and `litellm` remain strictly inside the external test runner environment—never inside the Rust backend server or its configuration schema (consistent with [scenario-snapshot-and-validation-prd.md](../prds/scenario-snapshot-and-validation-prd.md)).
- **No Committed Secrets**: Provider keys (`GEMINI_API_KEY`, `ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, etc.) are supplied only via runtime environment variables when invoking opt-in `llm` runs.
