# Dependency Graph Viewer UI

Standalone, read-only Svelte + Vite + Cytoscape.js graph explorer for the Dependency Graph MCP server.

## Quick Start

From the repository root:

```bash
# 1. Install UI dependencies (once)
make ui-install

# 2. Launch the UI dev server with same-origin proxy to http://127.0.0.1:8080
make ui

# Or build and serve the static bundle locally with the same-origin proxy:
make ui-preview
```

To point the proxy at a different backend URL (for example a port-forwarded cluster service or alternate port):

```bash
UI_API_TARGET=http://127.0.0.1:9090 make ui
```

## How CORS Is Avoided

Both `vite dev` and `vite preview` proxy `/api` (and `/snapshot`) requests to `API_TARGET` (`http://127.0.0.1:8080` by default). The browser fetches `/api/dependency-graph/v1/snapshot?format=json` from the same origin, requiring **zero** Rust backend modifications and **zero** CORS headers.

## Testing & Building

```bash
make ui-test   # Runs Vitest unit tests + svelte-check TypeScript verification
make ui-build  # Produces static bundle in ui/dist/
```
