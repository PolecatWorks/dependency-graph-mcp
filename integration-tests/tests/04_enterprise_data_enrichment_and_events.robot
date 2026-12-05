*** Settings ***
Library    Collections
Library    OperatingSystem
Library    DependencyGraphApiLibrary

*** Test Cases ***
Enterprise Data Pipeline API Enrichment Events And Cross Layer Blast Radius
    [Teardown]    Cleanup Suite 04 Fixtures

    Mcp Call Tool    app_register_dependencies    {"app_name": "robot-cust-api", "app_version": "1.0.0", "dependencies": [{"name": "openssl", "version": "3.0.12"}]}
    Mcp Call Tool    deployment_register    {"app_name": "robot-cust-api", "app_version": "1.0.0", "deployment_name": "robot-cust-api-prod", "environment": "prod"}
    Mcp Call Tool    infra_upsert_node    {"node_kind": "firewall", "name": "robot-egress-fw", "environment": "prod"}

    ${pipeline_json}=    Get File    ${CURDIR}/../fixtures/enterprise_pipeline.json
    ${reg}=    Mcp Call Tool    dataflow_register_pipeline    ${pipeline_json}
    Set Suite Variable    ${SUITE04_KEYS}    ${reg['resolved_keys']}

    ${gl_key}=    Set Variable    ${SUITE04_KEYS['gl_action']}
    ${fin_rep_key}=    Set Variable    ${SUITE04_KEYS['fin_rep']}
    ${fx_key}=    Set Variable    ${SUITE04_KEYS['fx_api']}
    ${alert_key}=    Set Variable    ${SUITE04_KEYS['alert_action']}

    # End-to-end lineage traces back to crates, APIs, tables, and scheduler
    ${lin}=    Mcp Call Tool    analyze_lineage    {"node_key": "${gl_key}", "direction": "dependencies", "max_depth": 20}
    ${dep_keys}=    Evaluate    [x['canonical_key'] for x in $lin['dependencies']]
    List Should Contain Value    ${dep_keys}    dep:crates.io:openssl@3.0.12
    List Should Contain Value    ${dep_keys}    ${SUITE04_KEYS['airflow']}
    List Should Contain Value    ${dep_keys}    ${SUITE04_KEYS['sftp_srv']}

    # Optional FX API outage => degraded (NOT total_outage)
    ${fx_blast}=    Mcp Call Tool    analyze_blast_radius    {"failed_node_keys": ["${fx_key}"]}
    ${fx_map}=    Evaluate    {x['canonical_key']: x['impact_level'] for x in $fx_blast['impacted_nodes']}
    Should Be Equal    ${fx_map['${fin_rep_key}']}    degraded
    Should Be Equal    ${fx_map['${gl_key}']}    degraded

    # Required crate openssl@3.0.12 outage => total_outage on fin_rep & gl_action, and alert_action in activated_failure_handlers
    ${ossl_blast}=    Mcp Call Tool    analyze_blast_radius    {"failed_node_keys": ["dep:crates.io:openssl@3.0.12"]}
    ${ossl_map}=    Evaluate    {x['canonical_key']: x['impact_level'] for x in $ossl_blast['impacted_nodes']}
    Should Be Equal    ${ossl_map['${fin_rep_key}']}    total_outage
    Should Be Equal    ${ossl_map['${gl_key}']}    total_outage
    Dictionary Should Not Contain Key    ${ossl_map}    ${alert_key}
    ${handlers}=    Evaluate    [x['canonical_key'] for x in $ossl_blast['activated_failure_handlers']]
    List Should Contain Value    ${handlers}    ${alert_key}

    # Commonality across Billing SFTP drop and Sales report finds shared scheduler
    ${cmf}=    Mcp Call Tool    analyze_common_mode_failures    {"target_keys": ["${SUITE04_KEYS['sftp_drop']}", "${SUITE04_KEYS['sales_rep']}"]}
    ${shared}=    Evaluate    [x['canonical_key'] for x in $cmf['shared_dependencies']]
    List Should Contain Value    ${shared}    ${SUITE04_KEYS['airflow']}

*** Keywords ***
Cleanup Suite 04 Fixtures
    ${has_keys}=    Run Keyword And Return Status    Variable Should Exist    ${SUITE04_KEYS}
    IF    ${has_keys}
        ${values}=    Get Dictionary Values    ${SUITE04_KEYS}
        FOR    ${key}    IN    @{values}
            Run Keyword And Ignore Error    Mcp Call Tool    dataflow_delete_node    {"canonical_key": "${key}", "force": true}
        END
    END
    Run Keyword And Ignore Error    Mcp Call Tool    app_delete    {"app_name": "robot-cust-api"}
    Run Keyword And Ignore Error    Mcp Call Tool    infra_delete_node    {"canonical_key": "deployment:robot-cust-api-prod", "force": true}
    Run Keyword And Ignore Error    Mcp Call Tool    infra_delete_node    {"canonical_key": "infra:firewall:prod:robot-egress-fw", "force": true}
