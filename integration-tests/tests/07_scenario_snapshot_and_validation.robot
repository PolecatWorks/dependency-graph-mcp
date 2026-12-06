*** Settings ***
Library    Collections
Library    OperatingSystem
Library    DependencyGraphApiLibrary

*** Test Cases ***
Reference Production Scenario Snapshot Import Export Diff And Risk Validation Work End To End
    [Teardown]    Cleanup Suite 07 Graph

    ${env_path}=    Resolve Scenario File    acme-finops/environment.yaml
    ${yaml_body}=    Get File    ${env_path}

    # 1. Atomically import Acme FinOps reference production scenario YAML
    ${imp}=    Snapshot Import    ${yaml_body}    content_type=application/yaml    replace=${True}
    Should Be Equal    ${imp['mode']}    scenario
    Should Be Equal    ${imp['replaced_existing']}    ${True}
    Should Be True    ${imp['nodes_upserted']} >= 30
    Should Be True    ${imp['edges_upserted']} >= 35

    # 2. Export canonical snapshot in YAML and verify key entities exist
    ${exp}=    Snapshot Export    fmt=yaml
    Should Contain    ${exp.headers['content-type']}    application/yaml
    Should Contain    ${exp.text}    infra:firewall:prod:egress-fw
    Should Contain    ${exp.text}    infra:firewall:dev:egress-fw
    Should Contain    ${exp.text}    infra:waf:cloudflare-global
    Should Contain    ${exp.text}    data:sftp_server:default:default:partner-sftp

    # 3. Non-mutating structural diff matches 100%
    ${diff_ok}=    Snapshot Diff    ${yaml_body}    content_type=application/yaml
    Should Be Equal    ${diff_ok['matches']}    ${True}
    Should Be Empty    ${diff_ok['missing_nodes']}
    Should Be Empty    ${diff_ok['extra_nodes']}
    Should Be Empty    ${diff_ok['missing_edges']}
    Should Be Empty    ${diff_ok['reversed_edges']}

    # 4. Behavioral checks via MCP tools match Acme FinOps production risk truths
    ${az_blast}=    Mcp Call Tool    analyze_blast_radius    {"failed_node_keys": ["infra:zone:prod:eu-west-1a"]}
    ${az_map}=    Evaluate    {x['canonical_key']: x['impact_level'] for x in $az_blast['impacted_nodes']}
    Should Be Equal    ${az_map['app:billing-api']}    degraded
    Should Be Equal    ${az_map['app:customer-api']}    total_outage
    Dictionary Should Not Contain Key    ${az_map}    deployment:billing-dev

    ${coupling}=    Mcp Call Tool    analyze_environment_coupling    {"environments": ["dev", "prod"], "include_software": false}
    Should Be Equal    ${coupling['isolated']}    ${False}
    ${shared_keys}=    Evaluate    [x['canonical_key'] for x in $coupling['shared_dependencies']]
    List Should Contain Value    ${shared_keys}    infra:waf:cloudflare-global
    List Should Contain Value    ${shared_keys}    data:sftp_server:default:default:partner-sftp

    # 5. Negative structural diff: delete deliberate prod -> dev link via MCP edge_delete and confirm /snapshot/diff detects it
    Mcp Call Tool    edge_delete    {"source_key": "data:external_service:external:prod:fx-rates-primary", "relation": "ROUTES_THROUGH", "target_key": "infra:firewall:dev:egress-fw"}
    ${diff_missing}=    Snapshot Diff    ${yaml_body}    content_type=application/yaml
    Should Be Equal    ${diff_missing['matches']}    ${False}
    ${missing_triples}=    Evaluate    [(e['source_key'], e['relation'], e['target_key']) for e in $diff_missing['missing_edges']]
    List Should Contain Value    ${missing_triples}    ${{ ('data:external_service:external:prod:fx-rates-primary', 'ROUTES_THROUGH', 'infra:firewall:dev:egress-fw') }}

*** Keywords ***
Resolve Scenario File
    [Arguments]    ${rel_path}
    ${in_cluster}=    Set Variable    ${CURDIR}/../examples/${rel_path}
    ${local_repo}=    Set Variable    ${CURDIR}/../../examples/${rel_path}
    ${in_cluster_exists}=    Run Keyword And Return Status    File Should Exist    ${in_cluster}
    IF    ${in_cluster_exists}
        RETURN    ${in_cluster}
    END
    File Should Exist    ${local_repo}
    RETURN    ${local_repo}

Cleanup Suite 07 Graph
    # Replace with an empty canonical snapshot so Suite 07 leaves the database completely clean
    ${empty_snap}=    Set Variable    {"format_version": 1, "nodes": [], "edges": []}
    Run Keyword And Ignore Error    Snapshot Import    ${empty_snap}    content_type=application/json    replace=${True}
