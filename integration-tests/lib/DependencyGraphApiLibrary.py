import json
import os
import requests


class DependencyGraphApiLibrary:
    """Robot Framework keyword library for Dependency Graph MCP (:8080) and HaMS (:8079)."""

    ROBOT_LIBRARY_SCOPE = "GLOBAL"

    def __init__(self, base_url=None, hams_url=None, api_prefix="/api/dependency-graph/v1"):
        self.base_url = (base_url or os.environ.get("BE_BASE_URL", "http://127.0.0.1:8080")).rstrip("/")
        self.hams_url = (hams_url or os.environ.get("HAMS_BE_URL", "http://127.0.0.1:8079")).rstrip("/")
        self.api_prefix = api_prefix.rstrip("/")
        self._req_id = 0

    def _next_id(self):
        self._req_id += 1
        return self._req_id

    def get_hams_endpoint(self, path):
        resp = requests.get(f"{self.hams_url}{path}", timeout=10)
        return resp

    def get_hello(self, prefixed=False):
        path = f"{self.api_prefix}/hello" if prefixed else "/hello"
        resp = requests.get(f"{self.base_url}{path}", timeout=10)
        return resp

    def mcp_raw_request(self, payload, endpoint_path=None, headers=None):
        path = endpoint_path or f"{self.api_prefix}/mcp"
        req_headers = {
            "Content-Type": "application/json",
            "Accept": "application/json, text/event-stream",
        }
        if headers is not None:
            req_headers = headers
        resp = requests.post(
            f"{self.base_url}{path}",
            json=payload,
            headers=req_headers,
            timeout=15,
        )
        return resp

    def mcp_initialize(self, protocol_version="2025-03-26"):
        resp = self.mcp_raw_request(
            {
                "jsonrpc": "2.0",
                "id": self._next_id(),
                "method": "initialize",
                "params": {
                    "protocolVersion": protocol_version,
                    "capabilities": {},
                    "clientInfo": {
                        "name": "robot-framework-suite",
                        "version": "0.1.0",
                    },
                },
            }
        )
        assert resp.status_code == 200, f"Expected 200, got {resp.status_code}: {resp.text}"
        return resp.json()["result"]

    def mcp_notify_initialized(self):
        resp = self.mcp_raw_request({"jsonrpc": "2.0", "method": "notifications/initialized"})
        assert resp.status_code == 202, f"Expected 202, got {resp.status_code}: {resp.text}"
        return resp.status_code

    def mcp_ping(self):
        resp = self.mcp_raw_request({"jsonrpc": "2.0", "id": self._next_id(), "method": "ping"})
        assert resp.status_code == 200, f"Expected 200, got {resp.status_code}: {resp.text}"
        return resp.json()["result"]

    def mcp_list_tools(self):
        resp = self.mcp_raw_request(
            {"jsonrpc": "2.0", "id": self._next_id(), "method": "tools/list", "params": {}}
        )
        assert resp.status_code == 200, f"Expected 200, got {resp.status_code}: {resp.text}"
        return resp.json()["result"]["tools"]

    def mcp_call_tool(self, name, arguments=None, expect_error=False):
        if isinstance(arguments, str):
            arguments = json.loads(arguments)
        resp = self.mcp_raw_request(
            {
                "jsonrpc": "2.0",
                "id": self._next_id(),
                "method": "tools/call",
                "params": {"name": name, "arguments": arguments or {}},
            }
        )
        assert resp.status_code == 200, f"Expected 200, got {resp.status_code}: {resp.text}"
        result = resp.json()["result"]
        is_error = bool(result.get("isError", False))
        text = result["content"][0]["text"]
        if expect_error:
            assert is_error, f"Expected tool '{name}' error, got success: {text}"
            return text
        assert not is_error, f"Unexpected tool '{name}' error: {text}"
        if "structuredContent" in result and result["structuredContent"] is not None:
            return result["structuredContent"]
        try:
            return json.loads(text)
        except json.JSONDecodeError:
            return text

    def mcp_list_prompts(self):
        resp = self.mcp_raw_request(
            {"jsonrpc": "2.0", "id": self._next_id(), "method": "prompts/list", "params": {}}
        )
        assert resp.status_code == 200, f"Expected 200, got {resp.status_code}: {resp.text}"
        return resp.json()["result"]["prompts"]

    def mcp_get_prompt(self, name, arguments=None):
        if isinstance(arguments, str):
            arguments = json.loads(arguments)
        resp = self.mcp_raw_request(
            {
                "jsonrpc": "2.0",
                "id": self._next_id(),
                "method": "prompts/get",
                "params": {"name": name, "arguments": arguments or {}},
            }
        )
        assert resp.status_code == 200, f"Expected 200, got {resp.status_code}: {resp.text}"
        return resp.json()

    def mcp_list_resources(self):
        resp = self.mcp_raw_request(
            {"jsonrpc": "2.0", "id": self._next_id(), "method": "resources/list", "params": {}}
        )
        assert resp.status_code == 200, f"Expected 200, got {resp.status_code}: {resp.text}"
        return resp.json()["result"]["resources"]

    def mcp_read_resource(self, uri):
        resp = self.mcp_raw_request(
            {
                "jsonrpc": "2.0",
                "id": self._next_id(),
                "method": "resources/read",
                "params": {"uri": uri},
            }
        )
        assert resp.status_code == 200, f"Expected 200, got {resp.status_code}: {resp.text}"
        return resp.json()

    def snapshot_import(self, body, content_type="application/yaml", replace=False):
        resp = requests.post(
            f"{self.base_url}{self.api_prefix}/snapshot/import",
            params={"replace": str(bool(replace)).lower()},
            data=body.encode("utf-8") if isinstance(body, str) else body,
            headers={"Content-Type": content_type, "Accept": "application/json"},
            timeout=15,
        )
        assert resp.status_code == 200, f"Expected 200, got {resp.status_code}: {resp.text}"
        return resp.json()

    def snapshot_export(self, fmt="yaml", environment=None, layer=None, domain=None):
        params = {"format": fmt}
        if environment:
            params["environment"] = environment
        if layer:
            params["layer"] = layer
        if domain:
            params["domain"] = domain
        resp = requests.get(
            f"{self.base_url}{self.api_prefix}/snapshot",
            params=params,
            timeout=15,
        )
        assert resp.status_code == 200, f"Expected 200, got {resp.status_code}: {resp.text}"
        return resp

    def snapshot_diff(self, body, content_type="application/yaml"):
        resp = requests.post(
            f"{self.base_url}{self.api_prefix}/snapshot/diff",
            data=body.encode("utf-8") if isinstance(body, str) else body,
            headers={"Content-Type": content_type, "Accept": "application/json"},
            timeout=15,
        )
        assert resp.status_code == 200, f"Expected 200, got {resp.status_code}: {resp.text}"
        return resp.json()
