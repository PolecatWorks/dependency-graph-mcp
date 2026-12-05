*** Settings ***
Library    DependencyGraphApiLibrary

*** Test Cases ***
HaMS Liveness Readiness Version And Metrics Are Healthy
    ${alive}=    Get Hams Endpoint    /hams/alive
    Should Be Equal As Integers    ${alive.status_code}    200

    ${ready}=    Get Hams Endpoint    /hams/ready
    Should Be Equal As Integers    ${ready.status_code}    200

    ${version}=    Get Hams Endpoint    /hams/version
    Should Be Equal As Integers    ${version.status_code}    200

    ${metrics}=    Get Hams Endpoint    /hams/metrics
    Should Be Equal As Integers    ${metrics.status_code}    200
    Should Contain    ${metrics.text}    dependency_graph_mcp_up

Primary Hello Endpoints Respond Successfully
    ${root}=    Get Hello    prefixed=${False}
    Should Be Equal As Integers    ${root.status_code}    200
    Should Be Equal    ${root.text}    Hello, World!

    ${prefixed}=    Get Hello    prefixed=${True}
    Should Be Equal As Integers    ${prefixed.status_code}    200
    Should Be Equal    ${prefixed.text}    Hello, World!
