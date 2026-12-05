*** Settings ***
Library    Collections
Library    DependencyGraphApiLibrary

*** Test Cases ***
MCP Prompts Discovery Rendering And Validation Work End To End
    ${init}=    Mcp Initialize
    Dictionary Should Contain Key    ${init['capabilities']}    tools
    Dictionary Should Contain Key    ${init['capabilities']}    prompts
    Dictionary Should Contain Key    ${init['capabilities']}    resources

    ${prompts}=    Mcp List Prompts
    ${p_count}=    Get Length    ${prompts}
    Should Be Equal As Integers    ${p_count}    5

    ${rendered}=    Mcp Get Prompt    model_enterprise_pipeline    {"domain": "billing", "environment": "prod"}
    ${text}=    Set Variable    ${rendered['result']['messages'][0]['content']['text']}
    Should Contain    ${text}    billing
    Should Contain    ${text}    dataflow_register_pipeline

    ${env_prompt}=    Mcp Get Prompt    audit_environment_isolation    {"environments": "dev,prod"}
    ${env_text}=    Set Variable    ${env_prompt['result']['messages'][0]['content']['text']}
    Should Contain    ${env_text}    analyze_environment_coupling
    Should Contain    ${env_text}    edge_delete

    ${missing_arg}=    Mcp Get Prompt    investigate_outage_blast_radius    {}
    Should Be Equal As Integers    ${missing_arg['error']['code']}    -32602

    ${unknown_prompt}=    Mcp Get Prompt    nonexistent_prompt    {}
    Should Be Equal As Integers    ${unknown_prompt['error']['code']}    -32602

MCP Static And Live Graph Summary Resources Work End To End
    [Teardown]    Cleanup Suite 05 Fixtures

    ${resources}=    Mcp List Resources
    ${r_count}=    Get Length    ${resources}
    Should Be Equal As Integers    ${r_count}    4

    ${guide}=    Mcp Read Resource    depgraph://docs/modeling-guide
    Should Be Equal    ${guide['result']['contents'][0]['mimeType']}    text/markdown
    Should Contain    ${guide['result']['contents'][0]['text']}    CALLS

    ${tax}=    Mcp Read Resource    depgraph://docs/taxonomy
    ${tax_json}=    Evaluate    __import__('json').loads($tax['result']['contents'][0]['text'])
    ${layer_count}=    Get Length    ${tax_json['layers']}
    Should Be Equal As Integers    ${layer_count}    6

    ${example}=    Mcp Read Resource    depgraph://docs/examples/enterprise-pipeline
    ${ex_json}=    Evaluate    __import__('json').loads($example['result']['contents'][0]['text'])
    Should Not Be Empty    ${ex_json['nodes']}

    # Register a node and confirm live depgraph://graph/summary reflects it
    ${up}=    Mcp Call Tool    dataflow_upsert_node    {"layer": "data", "node_kind": "table", "name": "robot-summary-probe", "domain": "summarytest", "environment": "prod"}
    Set Suite Variable    ${SUITE05_KEY}    ${up['canonical_key']}

    ${summary}=    Mcp Read Resource    depgraph://graph/summary
    ${sum_json}=    Evaluate    __import__('json').loads($summary['result']['contents'][0]['text'])
    Should Be True    ${sum_json['total_nodes']} >= 1
    Dictionary Should Contain Key    ${sum_json['counts_by_domain']}    summarytest

    ${unknown_res}=    Mcp Read Resource    depgraph://docs/unknown
    Should Be Equal As Integers    ${unknown_res['error']['code']}    -32002

*** Keywords ***
Cleanup Suite 05 Fixtures
    ${has_key}=    Run Keyword And Return Status    Variable Should Exist    ${SUITE05_KEY}
    IF    ${has_key}
        Run Keyword And Ignore Error    Mcp Call Tool    dataflow_delete_node    {"canonical_key": "${SUITE05_KEY}", "force": true}
    END
