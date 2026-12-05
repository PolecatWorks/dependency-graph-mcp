*** Settings ***
Library    Collections
Library    DependencyGraphApiLibrary

*** Test Cases ***
MCP Handshake Discovery Ping And Hello Tool Work End To End
    ${init}=    Mcp Initialize
    Should Be Equal    ${init['protocolVersion']}    2024-11-05
    Should Be Equal    ${init['serverInfo']['name']}    dependency-graph-mcp

    ${notif_status}=    Mcp Notify Initialized
    Should Be Equal As Integers    ${notif_status}    204

    ${ping}=    Mcp Ping
    Should Be Equal    ${ping}    ${{ {} }}

    ${tools}=    Mcp List Tools
    ${count}=    Get Length    ${tools}
    Should Be Equal As Integers    ${count}    21

    ${hello_args}=    Evaluate    {"name": " " * 2 + "Robot" + " " * 2}
    ${hello_ok}=    Mcp Call Tool    hello    ${hello_args}
    Should Be Equal    ${hello_ok}    Hello, Robot!

    ${empty_args}=    Evaluate    {"name": " " * 3}
    ${hello_err}=    Mcp Call Tool    hello    ${empty_args}    expect_error=${True}
    Should Contain    ${hello_err}    Error:

MCP Protocol Error Codes Conform To JSON-RPC 2.0
    ${missing_method}=    Mcp Raw Request    ${{ {"jsonrpc": "2.0", "id": 10} }}
    Should Be Equal As Integers    ${missing_method.json()['error']['code']}    -32600

    ${unknown_method}=    Mcp Raw Request    ${{ {"jsonrpc": "2.0", "id": 11, "method": "unknown/method"} }}
    Should Be Equal As Integers    ${unknown_method.json()['error']['code']}    -32601

    ${missing_tool_name}=    Mcp Raw Request    ${{ {"jsonrpc": "2.0", "id": 12, "method": "tools/call", "params": {}} }}
    Should Be Equal As Integers    ${missing_tool_name.json()['error']['code']}    -32602

    ${unknown_tool}=    Mcp Call Tool    nonexistent_tool    {}    expect_error=${True}
    Should Contain    ${unknown_tool}    Unknown MCP tool
