import { describe, it, expect, vi } from 'vitest';
import {
  DEFAULT_SNAPSHOT_URL,
  SnapshotApiError,
  fetchSnapshot,
  parseSnapshot,
} from './api';

const VALID_RAW = {
  format_version: 1,
  nodes: [
    {
      canonical_key: 'deployment:billing-prod',
      layer: 'deployment',
      node_kind: 'deployment',
      name: 'billing-prod',
      domain: 'finops',
      version: '2.1.0',
      ecosystem: null,
      environment: 'prod',
      metadata: { replicas: 3 },
    },
    {
      canonical_key: 'infra:waf:shared-waf',
      layer: 'infrastructure',
      node_kind: 'waf',
      name: 'shared-waf',
      domain: null,
      version: null,
      ecosystem: null,
      environment: null,
      metadata: {},
    },
  ],
  edges: [
    {
      source_key: 'deployment:billing-prod',
      target_key: 'infra:waf:shared-waf',
      relation: 'PROTECTED_BY',
      criticality: 'redundant',
      redundancy: 'active-active',
      redundancy_group: 'edge-waf',
      trigger_condition: null,
      dependency_scope: null,
      metadata: { tier: 'edge' },
    },
  ],
};

describe('parseSnapshot', () => {
  it('parses a valid CanonicalSnapshot with full fidelity', () => {
    const snap = parseSnapshot(VALID_RAW);
    expect(snap.format_version).toBe(1);
    expect(snap.nodes).toHaveLength(2);
    expect(snap.edges).toHaveLength(1);
    expect(snap.nodes[0].metadata).toEqual({ replicas: 3 });
    expect(snap.edges[0].redundancy_group).toBe('edge-waf');
  });

  it('parses an empty snapshot cleanly', () => {
    const snap = parseSnapshot({ format_version: 1, nodes: [], edges: [] });
    expect(snap).toEqual({ format_version: 1, nodes: [], edges: [] });
  });

  it('throws SnapshotApiError(parse) on non-object or missing arrays', () => {
    expect(() => parseSnapshot(null)).toThrowError(SnapshotApiError);
    try {
      parseSnapshot({ format_version: 1, nodes: 'bad', edges: [] });
    } catch (err) {
      expect(err).toBeInstanceOf(SnapshotApiError);
      expect((err as SnapshotApiError).kind).toBe('parse');
    }
  });

  it('throws SnapshotApiError(parse) when a node misses required fields', () => {
    const broken = {
      format_version: 1,
      nodes: [{ canonical_key: '', layer: 'software', node_kind: 'app', name: 'x' }],
      edges: [],
    };
    expect(() => parseSnapshot(broken)).toThrowError(SnapshotApiError);
  });

  it('throws SnapshotApiError(parse) when an edge misses required fields', () => {
    const broken = {
      format_version: 1,
      nodes: [],
      edges: [{ source_key: 'a', target_key: 'b', relation: '' }],
    };
    expect(() => parseSnapshot(broken)).toThrowError(SnapshotApiError);
  });
});

describe('fetchSnapshot', () => {
  it('fetches from DEFAULT_SNAPSHOT_URL and parses JSON response', async () => {
    const mockFetch = vi.fn().mockResolvedValue({
      ok: true,
      status: 200,
      statusText: 'OK',
      json: async () => VALID_RAW,
    } as unknown as Response);

    const snap = await fetchSnapshot(mockFetch);
    expect(mockFetch).toHaveBeenCalledWith(
      DEFAULT_SNAPSHOT_URL,
      expect.objectContaining({ headers: expect.objectContaining({ Accept: 'application/json' }) }),
    );
    expect(snap.nodes).toHaveLength(2);
  });

  it('throws SnapshotApiError(http) on non-2xx HTTP status', async () => {
    const mockFetch = vi.fn().mockResolvedValue({
      ok: false,
      status: 503,
      statusText: 'Service Unavailable',
      text: async () => '{"error":"db down"}',
    } as unknown as Response);

    await expect(fetchSnapshot(mockFetch)).rejects.toMatchObject({
      name: 'SnapshotApiError',
      kind: 'http',
      status: 503,
    });
  });

  it('throws SnapshotApiError(network) when fetch rejects', async () => {
    const mockFetch = vi.fn().mockRejectedValue(new TypeError('Failed to fetch'));

    await expect(fetchSnapshot(mockFetch)).rejects.toMatchObject({
      name: 'SnapshotApiError',
      kind: 'network',
    });
  });
});
