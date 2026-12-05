*** Settings ***
Library    Collections
Library    DependencyGraphApiLibrary

*** Test Cases ***
Node Edge Inspection Single Edge Deletion And Environment Isolation Analysis Work End To End
    [Teardown]    Cleanup Suite 06 Fixtures

    # 1. Register application with a shared crate and independent prod/dev deployments
    Mcp Call Tool    app_register_dependencies    {"app_name": "robot-iso-app", "app_version": "1.0.0", "dependencies": [{"name": "axum", "version": "0.8.9"}]}

    Mcp Call Tool    infra_upsert_node    {"node_kind": "firewall", "name": "robot-iso-fw", "environment": "prod"}
    Mcp Call Tool    infra_upsert_node    {"node_kind": "firewall", "name": "robot-iso-fw", "environment": "dev"}
    Mcp Call Tool    infra_upsert_node    {"node_kind": "waf", "name": "robot-global-waf"}

    Mcp Call Tool    deployment_register    {"app_name": "robot-iso-app", "app_version": "1.0.0", "deployment_name": "robot-iso-prod", "environment": "prod", "infrastructure_links": [{"relation": "ROUTES_THROUGH", "node_kind": "firewall", "name": "robot-iso-fw", "criticality": "required", "redundancy_group": "prod-egress"}, {"relation": "PROTECTED_BY", "node_kind": "waf", "name": "robot-global-waf", "shared": true}]}
    Mcp Call Tool    deployment_register    {"app_name": "robot-iso-app", "app_version": "1.0.0", "deployment_name": "robot-iso-dev", "environment": "dev", "infrastructure_links": [{"relation": "ROUTES_THROUGH", "node_kind": "firewall", "name": "robot-iso-fw", "criticality": "required", "redundancy_group": "dev-egress"}, {"relation": "PROTECTED_BY", "node_kind": "waf", "name": "robot-global-waf", "shared": true}]}

    # 2. Shared SFTP platform used by both prod and dev batch exports
    ${sftp}=    Mcp Call Tool    dataflow_upsert_node    {"layer": "data", "node_kind": "sftp_server", "name": "robot-shared-sftp"}
    ${prod_job}=    Mcp Call Tool    dataflow_upsert_node    {"layer": "processing", "node_kind": "batch_export", "name": "robot-iso-export", "domain": "billing", "environment": "prod"}
    ${dev_job}=    Mcp Call Tool    dataflow_upsert_node    {"layer": "processing", "node_kind": "batch_export", "name": "robot-iso-export", "domain": "billing", "environment": "dev"}
    Mcp Call Tool    dataflow_link    {"source_key": "${prod_job['canonical_key']}", "relation": "STORED_IN", "target_key": "${sftp['canonical_key']}"}
    Mcp Call Tool    dataflow_link    {"source_key": "${dev_job['canonical_key']}", "relation": "STORED_IN", "target_key": "${sftp['canonical_key']}"}

    # 3. Inspect node & edge with node_get and edge_get
    ${node_detail}=    Mcp Call Tool    node_get    {"canonical_key": "deployment:robot-iso-prod"}
    Should Be Equal    ${node_detail['node']['canonical_key']}    deployment:robot-iso-prod
    ${fw_edge}=    Mcp Call Tool    edge_get    {"source_key": "deployment:robot-iso-prod", "relation": "ROUTES_THROUGH", "target_key": "infra:firewall:prod:robot-iso-fw"}
    Should Be Equal    ${fw_edge['criticality']}    required
    Should Be Equal    ${fw_edge['redundancy_group']}    prod-egress
    Should Be Equal    ${fw_edge['dependency_polarity']}    source_depends_on_target

    # 4. Environment independence: failing sole prod firewall causes total_outage on app despite healthy dev
    ${prod_blast}=    Mcp Call Tool    analyze_blast_radius    {"failed_node_keys": ["infra:firewall:prod:robot-iso-fw"]}
    ${prod_envs}=    Set Variable    ${prod_blast['impacted_environments']}
    Should Be Equal    ${prod_envs}    ${{ ['prod'] }}
    ${prod_app_map}=    Evaluate    {x['canonical_key']: x['impact_level'] for x in $prod_blast['impacted_applications']}
    Should Be Equal    ${prod_app_map['app:robot-iso-app']}    total_outage

    # 5. Introduce accidental prod -> dev boundary crossing and run analyze_environment_coupling
    Mcp Call Tool    topology_link    {"source_key": "deployment:robot-iso-prod", "relation": "ROUTES_THROUGH", "target_key": "infra:firewall:dev:robot-iso-fw"}

    ${coupling}=    Mcp Call Tool    analyze_environment_coupling    {"environments": ["dev", "prod"], "include_software": false}
    Should Be Equal    ${coupling['isolated']}    ${False}
    ${shared_keys}=    Evaluate    [x['canonical_key'] for x in $coupling['shared_dependencies']]
    List Should Contain Value    ${shared_keys}    infra:waf:robot-global-waf
    List Should Contain Value    ${shared_keys}    ${sftp['canonical_key']}
    List Should Not Contain Value    ${shared_keys}    dep:crates.io:axum@0.8.9

    ${crossings}=    Evaluate    [(c['source_environment'], c['target_environment'], c['target_key'], c['crossing_type']) for c in $coupling['boundary_crossings']]
    List Should Contain Value    ${crossings}    ${{ ('prod', 'dev', 'infra:firewall:dev:robot-iso-fw', 'direct') }}

    # 6. Sever accidental prod -> dev edge via edge_delete without deleting either endpoint node
    ${del_res}=    Mcp Call Tool    edge_delete    {"source_key": "deployment:robot-iso-prod", "relation": "ROUTES_THROUGH", "target_key": "infra:firewall:dev:robot-iso-fw"}
    Should Be Equal    ${del_res['deleted']}    ${True}

    ${missing_edge}=    Mcp Call Tool    edge_get    {"source_key": "deployment:robot-iso-prod", "relation": "ROUTES_THROUGH", "target_key": "infra:firewall:dev:robot-iso-fw"}    expect_error=${True}
    Should Contain    ${missing_edge}    Error:

    ${prod_still_exists}=    Mcp Call Tool    node_get    {"canonical_key": "deployment:robot-iso-prod"}
    Should Be Equal    ${prod_still_exists['node']['canonical_key']}    deployment:robot-iso-prod
    ${dev_fw_still_exists}=    Mcp Call Tool    node_get    {"canonical_key": "infra:firewall:dev:robot-iso-fw"}
    Should Be Equal    ${dev_fw_still_exists['node']['canonical_key']}    infra:firewall:dev:robot-iso-fw

    ${after_fix}=    Mcp Call Tool    analyze_environment_coupling    {"environments": ["dev", "prod"], "include_software": false}
    Should Be Empty    ${after_fix['boundary_crossings']}

*** Keywords ***
Cleanup Suite 06 Fixtures
    Run Keyword And Ignore Error    Mcp Call Tool    app_delete    {"app_name": "robot-iso-app"}
    FOR    ${key}    IN    processing:batch_export:billing:prod:robot-iso-export    processing:batch_export:billing:dev:robot-iso-export    data:sftp_server:default:default:robot-shared-sftp
        Run Keyword And Ignore Error    Mcp Call Tool    dataflow_delete_node    {"canonical_key": "${key}", "force": true}
    END
    FOR    ${key}    IN    deployment:robot-iso-prod    deployment:robot-iso-dev    infra:firewall:prod:robot-iso-fw    infra:firewall:dev:robot-iso-fw    infra:waf:robot-global-waf
        Run Keyword And Ignore Error    Mcp Call Tool    infra_delete_node    {"canonical_key": "${key}", "force": true}
    END
