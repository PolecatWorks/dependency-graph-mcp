*** Settings ***
Library    Collections
Library    DependencyGraphApiLibrary

*** Test Cases ***
Software Crates Deployment Topology And Common Mode Failure Analysis
    [Teardown]    Cleanup Suite 03 Fixtures

    Mcp Call Tool    app_register_dependencies    {"app_name": "robot-depgraph", "app_version": "0.1.0", "dependencies": [{"name": "axum", "version": "0.8.9"}, {"name": "sqlx", "version": "0.8.6"}]}
    Mcp Call Tool    app_register_dependencies    {"app_name": "robot-graphrag", "app_version": "0.1.0", "dependencies": [{"name": "axum", "version": "0.8.9"}, {"name": "sqlx", "version": "0.8.6"}]}

    Mcp Call Tool    infra_upsert_node    {"node_kind": "cluster", "name": "robot-k8s-a", "environment": "prod"}
    Mcp Call Tool    infra_upsert_node    {"node_kind": "cluster", "name": "robot-k8s-b", "environment": "prod"}
    Mcp Call Tool    infra_upsert_node    {"node_kind": "zone", "name": "robot-az-a", "environment": "prod"}
    Mcp Call Tool    infra_upsert_node    {"node_kind": "zone", "name": "robot-az-b", "environment": "prod"}
    Mcp Call Tool    infra_upsert_node    {"node_kind": "waf", "name": "robot-waf", "environment": "prod"}

    Mcp Call Tool    topology_link    {"source_key": "infra:cluster:prod:robot-k8s-a", "relation": "LOCATED_IN", "target_key": "infra:zone:prod:robot-az-a"}
    Mcp Call Tool    topology_link    {"source_key": "infra:cluster:prod:robot-k8s-b", "relation": "LOCATED_IN", "target_key": "infra:zone:prod:robot-az-b"}

    Mcp Call Tool    deployment_register    {"app_name": "robot-depgraph", "app_version": "0.1.0", "deployment_name": "robot-dg-a", "environment": "prod", "infrastructure_links": [{"relation": "RUNS_ON", "node_kind": "cluster", "name": "robot-k8s-a"}, {"relation": "PROTECTED_BY", "node_kind": "waf", "name": "robot-waf"}]}
    Mcp Call Tool    deployment_register    {"app_name": "robot-depgraph", "app_version": "0.1.0", "deployment_name": "robot-dg-b", "environment": "prod", "infrastructure_links": [{"relation": "RUNS_ON", "node_kind": "cluster", "name": "robot-k8s-b"}, {"relation": "PROTECTED_BY", "node_kind": "waf", "name": "robot-waf"}]}
    Mcp Call Tool    deployment_register    {"app_name": "robot-graphrag", "app_version": "0.1.0", "deployment_name": "robot-gr-a", "environment": "prod", "infrastructure_links": [{"relation": "RUNS_ON", "node_kind": "cluster", "name": "robot-k8s-a"}, {"relation": "PROTECTED_BY", "node_kind": "waf", "name": "robot-waf"}]}

    ${cmf}=    Mcp Call Tool    analyze_common_mode_failures    {"app_names": ["robot-depgraph", "robot-graphrag"]}
    ${shared_keys}=    Evaluate    [x['canonical_key'] for x in $cmf['shared_dependencies']]
    List Should Contain Value    ${shared_keys}    dep:crates.io:axum@0.8.9
    List Should Contain Value    ${shared_keys}    infra:waf:prod:robot-waf

    ${az_blast}=    Mcp Call Tool    analyze_blast_radius    {"failed_node_keys": ["infra:zone:prod:robot-az-a"]}
    ${impacts}=    Evaluate    {x['canonical_key']: x['impact_level'] for x in $az_blast['impacted_applications']}
    Should Be Equal    ${impacts['app:robot-depgraph']}    degraded
    Should Be Equal    ${impacts['app:robot-graphrag']}    total_outage

    ${waf_blast}=    Mcp Call Tool    analyze_blast_radius    {"failed_node_keys": ["infra:waf:prod:robot-waf"]}
    ${waf_impacts}=    Evaluate    {x['canonical_key']: x['impact_level'] for x in $waf_blast['impacted_applications']}
    Should Be Equal    ${waf_impacts['app:robot-depgraph']}    total_outage
    Should Be Equal    ${waf_impacts['app:robot-graphrag']}    total_outage

*** Keywords ***
Cleanup Suite 03 Fixtures
    Run Keyword And Ignore Error    Mcp Call Tool    app_delete    {"app_name": "robot-depgraph"}
    Run Keyword And Ignore Error    Mcp Call Tool    app_delete    {"app_name": "robot-graphrag"}
    FOR    ${key}    IN    deployment:robot-dg-a    deployment:robot-dg-b    deployment:robot-gr-a    infra:cluster:prod:robot-k8s-a    infra:cluster:prod:robot-k8s-b    infra:zone:prod:robot-az-a    infra:zone:prod:robot-az-b    infra:waf:prod:robot-waf
        Run Keyword And Ignore Error    Mcp Call Tool    infra_delete_node    {"canonical_key": "${key}", "force": true}
    END
