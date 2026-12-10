# Spec 15: Opt-In Provider-Agnostic LLM MCP Evaluation Suite & Optional LLM-as-Judge

- **Status**: `draft`
- **Source Architecture**: [Unified Robot Framework Testing](../architecture/robot-testing-and-llm-eval.md)
- **Related PRDs / Specs**: [Reference Production Scenarios, Structured Snapshot I/O & Validation PRD](../prds/scenario-snapshot-and-validation-prd.md), [Spec 08 — MCP Prompts & Reference/Summary Resources](./08-mcp-prompts-and-resources-spec.md), [Spec 11 — Scenario Snapshot I/O & Validation](./11-scenario-snapshot-io-and-validation-spec.md), [Spec 14 — Robot Tag Filtering & Graph Viewer UI E2E Suite](./14-robot-tag-filtering-and-ui-e2e-spec.md)

---

## 1. Objective

Enable opt-in, provider-agnostic LLM conversational testing inside Robot Framework (`llm` tag, strictly excluded from default CI) so developers can:
1. Verify that real LLMs discover and pick up the server's live MCP tools, prompts, and resources during a multi-turn conversation.
2. Load a compact infrastructure + data pipeline design conversationally via an LLM and verify the resulting graph **deterministically** via `DependencyGraphApiLibrary`.
3. Carry out natural-language blast-radius and environment-isolation analysis via an LLM, graded by deterministic tool-pickup + fact checks and an **optional** flag-gated LLM-as-judge rubric (`LLM_JUDGE=true`).

> [!NOTE]
> **Phased Scope (Phase 1)**: This spec intentionally starts with a compact, low-token infra + data fixture (`llm_small_design`). Once Phase 1 is verified working end-to-end, we will prompt the user before expanding to multi-turn evaluation of the full [Acme FinOps](../../examples/acme-finops/README.md) scenario.

---

## 2. Isolated Dependencies (`integration-tests/requirements-llm.txt`)

```text
-r requirements.txt
mcp>=1.9.0,<2.0.0
litellm>=1.70.0
pyyaml>=6.0
pytest>=8.0
```

- Installed into `integration-tests/.venv-llm` when `ROBOT_PROFILE=llm` (never installed in K8s `robot-test-runner` CI pods or default `make test-robot`).

---

## 3. Provider-Agnostic Keyword Library (`integration-tests/lib/McpLlmAgentLibrary.py`)

### 3.1 Runtime Configuration (Fail-Fast)
Read at library initialization / keyword invocation (from constructor args or environment variables, with Robot variables taking precedence):
- `LLM_MODEL`: **Required** for live LLM calls (e.g. `gemini/gemini-2.5-flash`, `anthropic/claude-sonnet-4-20250514`, `openai/gpt-4o-mini`, `ollama/qwen2.5:14b`). Missing `LLM_MODEL` raises an immediate actionable `ValueError` during `Start Llm Conversation` / `Send Llm Turn`.
- `MCP_URL`: defaults to `${BE_BASE_URL}/api/dependency-graph/v1/mcp` (`http://127.0.0.1:8080/api/dependency-graph/v1/mcp`).
- `LLM_MAX_TURNS`: integer cap on tool-calling loop iterations per user turn (default `15`).
- `LLM_TEMPERATURE`: float (default `0.0`).
- `LLM_TIMEOUT_SECONDS`: integer per completion call (default `120`).
- `LLM_JUDGE`: boolean string (`true`/`false`, default `false`).
- `LLM_JUDGE_MODEL`: optional judge model override (defaults to `LLM_MODEL`).

### 3.2 Structured Trace & Result Payloads
- **`ToolCallRecord`** (dict):
  ```json
  {
    "turn": 1,
    "name": "infra_upsert_node",
    "arguments": {"node_kind": "zone", "name": "az-a", "environment": "prod"},
    "is_error": false,
    "result_preview": "{...}",
    "duration_ms": 14
  }
  ```
- **`ConversationResult`** (dict):
  ```json
  {
    "model": "gemini/gemini-2.5-flash",
    "turns": 4,
    "final_text": "...",
    "tool_calls": [ ... ],
    "prompt_tokens": 1240,
    "completion_tokens": 380
  }
  ```
- **`JudgeVerdict`** (dict):
  ```json
  {
    "skipped": false,
    "passed": true,
    "score": 0.95,
    "rationale": "...",
    "missing_facts": [],
    "hallucinations": []
  }
  ```

### 3.3 Robot Keywords

| Keyword | Signature | Behavior |
| :--- | :--- | :--- |
| `Start Llm Conversation` | `system_prompt=None, mcp_prompt_name=None, mcp_prompt_args=None, resource_uris=None` | Resets conversation messages and tool trace. Connects to `MCP_URL` via Streamable HTTP (`mcp.client.streamable_http`), performs `initialize` + `tools/list`, optionally loads an MCP prompt via `prompts/get` and/or static/live resources via `resources/read` (e.g. `depgraph://docs/modeling-guide`) into the system context. |
| `Send Llm Turn` | `user_message, max_turns=None` | Appends `user_message`, runs a bounded `litellm.completion` + live MCP `tools/call` loop until the model emits a final text response (or `max_turns` is exceeded, failing explicitly). Logs a formatted readable transcript (each tool call, arguments, error status, and final text) to Robot `log.html`. Returns `ConversationResult`. |
| `Get Llm Tool Trace` | *(none)* | Returns the list of `ToolCallRecord` dicts accumulated across the current conversation. |
| `Tool Should Have Been Called` | `tool_name, min_calls=1` | Asserts `tool_name` appears at least `min_calls` times in the conversation tool trace. |
| `Any Tool Should Have Been Called` | `tool_names` | Asserts at least one tool in `tool_names` (list or comma-separated string) was called. |
| `Tool Error Count Should Be At Most` | `max_errors` | Counts `ToolCallRecord` entries where `is_error == True` and fails if count exceeds `max_errors`. |
| `Response Should Mention Facts` | `response_text, expected_terms, case_sensitive=False` | Deterministic check asserting every term (or regex/alias group) in `expected_terms` appears in `response_text`. |
| `Judge Response Against Rubric` | `question, response_text, rubric, ground_truth_json=None, force=False` | If `LLM_JUDGE` is `false` and `force` is `False`, logs an INFO message (`Optional LLM-as-judge disabled; set LLM_JUDGE=true to enable`) and returns `{"skipped": True, "passed": True}`. Otherwise calls `litellm.completion` (`LLM_JUDGE_MODEL`) with strict JSON schema output, logs verdict + rationale to `log.html`, and fails if `passed` is `False`. |

### 3.4 MCP Tool Schema Translation
- Converts each MCP tool from `tools/list` (`name`, `description`, `inputSchema`) into OpenAI/LiteLLM function-calling tool format (`{"type": "function", "function": {"name": ..., "description": ..., "parameters": ...}}`).
- Handles JSON argument parsing defensively: malformed JSON tool arguments from an LLM are returned back to the model as a structured tool error (and recorded with `is_error=True`) rather than crashing the runner, so protocol hygiene assertions accurately capture model mistakes.

---

## 4. Phase 1 Compact Fixtures (`integration-tests/fixtures/llm_small_design/`)

A focused, fast-to-load topology spanning **Software, Deployment, Infrastructure, Data, Processing, and Events** (~12–15 nodes) to validate tool pickup quickly with minimal tokens:

1. **`design_prompt.md`**: Clear natural-language engineering brief describing:
   - **Services & Infra**:
     - `checkout-api` (`v1.0.0`, depends on `axum@0.8.9`) deployed in **multi-AZ `prod`** (`checkout-prod-a` on `k8s-a` in `az-a`, `checkout-prod-b` on `k8s-b` in `az-b`) and **single-AZ `dev`** (`checkout-dev` on `k8s-dev` in `az-dev`).
     - `ledger-api` (`v1.0.0`, depends on `axum@0.8.9`) deployed in **single-AZ `prod`** (`ledger-prod` on `k8s-a` in `az-a`).
     - Global shared WAF `edge-waf` protecting all deployments; environment-scoped `egress-fw` in `prod` and `dev`.
   - **Data & Event Pipeline**:
     - Nightly `ledger-export` job (domain `finance`, `prod`) reads `ledger-db` table, calls required `ledger-api`, calls optional `fx-quote-api` (`external_service`, `prod`), writes output to shared `partner-sftp`, and triggers `on_failure` notification `ops-pagerduty`.
     - One deliberate misconfiguration: `fx-quote-api` (`prod`) routes through the `dev` `egress-fw` firewall (for environment-isolation auditing).
2. **`reference_snapshot.yaml`**: Deterministic scenario/snapshot YAML matching the exact same compact topology, used to seed Test 2 cleanly so analysis evaluation is decoupled from Test 1 loading variance.

---

## 5. Robot LLM Eval Suite (`integration-tests/tests/09_llm_mcp_tool_pickup_and_analysis.robot`)

- **Settings**:
  - `Test Tags    llm    opt-in`
  - `Library    Collections`
  - `Library    OperatingSystem`
  - `Library    DependencyGraphApiLibrary`
  - `Library    McpLlmAgentLibrary`

### Test Cases
1. **`LLM Loads Compact Infra And Data Design Via MCP Tools`**:
   - `[Teardown]` clears graph via empty `Snapshot Import`.
   - Seeds empty graph (`replace=${True}`).
   - Calls `Start Llm Conversation    resource_uris=${{ ['depgraph://docs/modeling-guide'] }}`.
   - Loads `integration-tests/fixtures/llm_small_design/design_prompt.md` and calls `Send Llm Turn`.
   - **Layer 1 (Deterministic Tool Pickup)**:
     - `Any Tool Should Have Been Called    app_register_dependencies,infra_upsert_node,deployment_register`
     - `Tool Should Have Been Called    deployment_register`
     - `Any Tool Should Have Been Called    dataflow_register_pipeline,dataflow_upsert_node`
     - `Tool Error Count Should Be At Most    3`
   - **Layer 2 (Deterministic Graph & Risk Verification via `DependencyGraphApiLibrary`)**:
     - Export live snapshot (`Snapshot Export    fmt=json`) and verify non-empty nodes across `software`, `deployment`, `infrastructure`, `data`, and `processing` layers.
     - Run `analyze_blast_radius` on the `az-a` node key discovered in the exported snapshot (matching by layer/kind/name so minor naming variance doesn't cause false failures) and assert `checkout-api` is `degraded` while `ledger-api` is `total_outage`.
     - Run `analyze_environment_coupling` on `["dev", "prod"]` (`include_software=false`) and assert `isolated` is `${False}` with at least one shared global/cross-env dependency or boundary crossing detected.
2. **`LLM Performs Blast Radius And Environment Isolation Analysis Via MCP Tools`**:
   - `[Teardown]` clears graph via empty `Snapshot Import`.
   - Seeds `integration-tests/fixtures/llm_small_design/reference_snapshot.yaml` via `Snapshot Import` (`replace=${True}`).
   - Calls `Start Llm Conversation`.
   - Sends natural-language SRE/auditor question asking:
     1. What happens to `checkout-api` vs. `ledger-api` if `az-a` fails?
     2. What happens to `ledger-export` if `fx-quote-api` fails?
     3. Are `prod` and `dev` isolated, or are there shared dependencies / boundary crossings?
   - **Layer 1 (Deterministic Tool Pickup)**:
     - `Tool Should Have Been Called    analyze_blast_radius`
     - `Tool Should Have Been Called    analyze_environment_coupling`
     - `Tool Error Count Should Be At Most    2`
   - **Layer 3a (Deterministic Fact Checks)**:
     - `Response Should Mention Facts` on `final_text` for key canonical outcomes (`checkout-api`, `degraded`, `ledger-api`, `edge-waf` / `partner-sftp` / `egress-fw`).
   - **Layer 3b (Optional LLM-as-Judge)**:
     - Calls `Judge Response Against Rubric` with the deterministic tool ground truth and rubric (skipped cleanly when `LLM_JUDGE=false`; active when `LLM_JUDGE=true`).

---

## 6. Root `Makefile` Targets

- `test-robot-llm`: runs `ROBOT_PROFILE=llm ./integration-tests/run-tests-local.sh` (requires `LLM_MODEL` + provider API key env var; optional `LLM_JUDGE=true`, `LLM_JUDGE_MODEL=...`).
- `test-robot-llm-unit`: runs `integration-tests/.venv-llm/bin/pytest integration-tests/tests_unit` to deterministically unit-test `McpLlmAgentLibrary` with mocked MCP client & mocked `litellm` completions.

---

## 7. TDD & Verification Strategy

1. **Deterministic Python Unit Tests (`integration-tests/tests_unit/test_mcp_llm_agent_library.py`)**:
   - Written first (strict TDD) with mocked MCP client and mocked `litellm.completion`:
     - Fails fast when `LLM_MODEL` is missing.
     - Translates MCP `tools/list` items into valid LiteLLM function definitions.
     - Executes multi-turn tool-calling loop, dispatches `tools/call`, handles tool errors + invalid JSON arguments gracefully, records `ToolCallRecord` trace, and enforces `max_turns`.
     - Verifies `Tool Should Have Been Called`, `Any Tool Should Have Been Called`, `Tool Error Count Should Be At Most`, `Response Should Mention Facts`.
     - Verifies `Judge Response Against Rubric` skips LLM calls when `LLM_JUDGE=false`, and parses structured pass/fail verdicts when `LLM_JUDGE=true`.
2. **Fixture Round-Trip Verification**:
   - Verify `reference_snapshot.yaml` imports cleanly via `Snapshot Import` and produces the exact expected `analyze_blast_radius` and `analyze_environment_coupling` answers deterministically.
3. **Tag Isolation Verification**:
   - Confirm `make test-robot` and `run-tests.sh` (`--include ci --exclude llm --exclude ui`) exclude `09_llm_mcp_tool_pickup_and_analysis.robot`.
   - Confirm `robot --dryrun --include llm integration-tests/tests` selects only `09_llm_mcp_tool_pickup_and_analysis.robot`.
4. **Live Opt-In Verification & Phase 2 Prompt**:
   - Verify live execution with `make test-robot-llm` (when user supplies a model/key) and prompt the user to expand to full [`examples/acme-finops/`](../../examples/acme-finops/README.md) multi-turn suites once Phase 1 passes.
