import type { CanonicalSnapshot, SnapshotEdge, SnapshotNode } from './types';

export const DEFAULT_SNAPSHOT_URL = '/api/dependency-graph/v1/snapshot?format=json';

export type SnapshotApiErrorKind = 'network' | 'http' | 'parse';

export class SnapshotApiError extends Error {
  readonly kind: SnapshotApiErrorKind;
  readonly status?: number;

  constructor(kind: SnapshotApiErrorKind, message: string, status?: number) {
    super(message);
    this.name = 'SnapshotApiError';
    this.kind = kind;
    this.status = status;
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function requireNonEmptyString(obj: Record<string, unknown>, field: string, ctx: string): string {
  const val = obj[field];
  if (typeof val !== 'string' || val.trim().length === 0) {
    throw new SnapshotApiError('parse', `${ctx}.${field} must be a non-empty string`);
  }
  return val;
}

function optionalStringOrNull(
  obj: Record<string, unknown>,
  field: string,
  ctx: string,
): string | null {
  const val = obj[field];
  if (val === undefined || val === null) {
    return null;
  }
  if (typeof val !== 'string') {
    throw new SnapshotApiError('parse', `${ctx}.${field} must be a string or null`);
  }
  return val;
}

function parseMetadata(
  obj: Record<string, unknown>,
  ctx: string,
): Record<string, unknown> {
  const val = obj.metadata;
  if (val === undefined || val === null) {
    return {};
  }
  if (!isRecord(val)) {
    throw new SnapshotApiError('parse', `${ctx}.metadata must be a JSON object`);
  }
  return val;
}

function parseNode(raw: unknown, index: number): SnapshotNode {
  const ctx = `nodes[${index}]`;
  if (!isRecord(raw)) {
    throw new SnapshotApiError('parse', `${ctx} must be an object`);
  }
  return {
    canonical_key: requireNonEmptyString(raw, 'canonical_key', ctx),
    layer: requireNonEmptyString(raw, 'layer', ctx),
    node_kind: requireNonEmptyString(raw, 'node_kind', ctx),
    name: requireNonEmptyString(raw, 'name', ctx),
    domain: optionalStringOrNull(raw, 'domain', ctx),
    version: optionalStringOrNull(raw, 'version', ctx),
    ecosystem: optionalStringOrNull(raw, 'ecosystem', ctx),
    environment: optionalStringOrNull(raw, 'environment', ctx),
    metadata: parseMetadata(raw, ctx),
  };
}

function parseEdge(raw: unknown, index: number): SnapshotEdge {
  const ctx = `edges[${index}]`;
  if (!isRecord(raw)) {
    throw new SnapshotApiError('parse', `${ctx} must be an object`);
  }
  return {
    source_key: requireNonEmptyString(raw, 'source_key', ctx),
    target_key: requireNonEmptyString(raw, 'target_key', ctx),
    relation: requireNonEmptyString(raw, 'relation', ctx),
    criticality: requireNonEmptyString(raw, 'criticality', ctx),
    redundancy: optionalStringOrNull(raw, 'redundancy', ctx),
    redundancy_group: optionalStringOrNull(raw, 'redundancy_group', ctx),
    trigger_condition: optionalStringOrNull(raw, 'trigger_condition', ctx),
    dependency_scope: optionalStringOrNull(raw, 'dependency_scope', ctx),
    metadata: parseMetadata(raw, ctx),
  };
}

export function parseSnapshot(raw: unknown): CanonicalSnapshot {
  if (!isRecord(raw)) {
    throw new SnapshotApiError('parse', 'Snapshot payload must be a JSON object');
  }
  if (typeof raw.format_version !== 'number' || !Number.isFinite(raw.format_version)) {
    throw new SnapshotApiError('parse', 'Snapshot format_version must be a number');
  }
  if (!Array.isArray(raw.nodes)) {
    throw new SnapshotApiError('parse', 'Snapshot nodes must be an array');
  }
  if (!Array.isArray(raw.edges)) {
    throw new SnapshotApiError('parse', 'Snapshot edges must be an array');
  }

  return {
    format_version: raw.format_version,
    nodes: raw.nodes.map((node, idx) => parseNode(node, idx)),
    edges: raw.edges.map((edge, idx) => parseEdge(edge, idx)),
  };
}

export async function fetchSnapshot(
  fetchImpl: typeof fetch = fetch,
  url: string = DEFAULT_SNAPSHOT_URL,
): Promise<CanonicalSnapshot> {
  let response: Response;
  try {
    response = await fetchImpl(url, {
      method: 'GET',
      headers: {
        Accept: 'application/json',
      },
    });
  } catch (err) {
    const detail = err instanceof Error ? err.message : String(err);
    throw new SnapshotApiError(
      'network',
      `Unable to reach Dependency Graph API (${url}): ${detail}`,
    );
  }

  if (!response.ok) {
    let bodySnippet = '';
    try {
      const text = await response.text();
      if (text.trim().length > 0) {
        bodySnippet = `: ${text.trim().slice(0, 200)}`;
      }
    } catch {
      // ignore secondary read error
    }
    throw new SnapshotApiError(
      'http',
      `API returned HTTP ${response.status} ${response.statusText}${bodySnippet}`,
      response.status,
    );
  }

  let json: unknown;
  try {
    json = await response.json();
  } catch (err) {
    const detail = err instanceof Error ? err.message : String(err);
    throw new SnapshotApiError('parse', `Invalid JSON from snapshot endpoint: ${detail}`);
  }

  return parseSnapshot(json);
}
