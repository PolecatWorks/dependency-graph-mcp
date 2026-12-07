import { describe, it, expect } from 'vitest';
import type { CanonicalSnapshot, GraphFilters } from './types';
import {
  CANONICAL_LAYERS,
  UNSCOPED_VALUE,
  createEmptyFilters,
  extractFacets,
  filterSnapshot,
  getNeighborSummary,
  layerColor,
  searchNodes,
  toCytoscapeElements,
} from './graph';

const SAMPLE_SNAPSHOT: CanonicalSnapshot = {
  format_version: 1,
  nodes: [
    {
      canonical_key: 'app:billing@1.0.0',
      layer: 'software',
      node_kind: 'application_version',
      name: 'billing',
      domain: 'finops',
      version: '1.0.0',
      ecosystem: 'crates.io',
      environment: null,
      metadata: {},
    },
    {
      canonical_key: 'deployment:billing-prod',
      layer: 'deployment',
      node_kind: 'deployment',
      name: 'billing-prod',
      domain: 'finops',
      version: null,
      ecosystem: null,
      environment: 'prod',
      metadata: {},
    },
    {
      canonical_key: 'deployment:billing-dev',
      layer: 'deployment',
      node_kind: 'deployment',
      name: 'billing-dev',
      domain: 'finops',
      version: null,
      ecosystem: null,
      environment: 'dev',
      metadata: {},
    },
    {
      canonical_key: 'infra:waf:global-waf',
      layer: 'infrastructure',
      node_kind: 'waf',
      name: 'global-waf',
      domain: null,
      version: null,
      ecosystem: null,
      environment: null,
      metadata: {},
    },
    {
      canonical_key: 'custom:thing:alpha',
      layer: 'custom_layer',
      node_kind: 'custom',
      name: 'alpha-custom',
      domain: 'ops',
      version: null,
      ecosystem: null,
      environment: 'prod',
      metadata: {},
    },
  ],
  edges: [
    {
      source_key: 'app:billing@1.0.0',
      target_key: 'deployment:billing-prod',
      relation: 'DEPLOYED_AS',
      criticality: 'required',
      redundancy: null,
      redundancy_group: null,
      trigger_condition: null,
      dependency_scope: null,
      metadata: {},
    },
    {
      source_key: 'deployment:billing-prod',
      target_key: 'infra:waf:global-waf',
      relation: 'PROTECTED_BY',
      criticality: 'redundant',
      redundancy: 'active-active',
      redundancy_group: 'edge-waf',
      trigger_condition: null,
      dependency_scope: null,
      metadata: {},
    },
    {
      source_key: 'deployment:billing-dev',
      target_key: 'infra:waf:global-waf',
      relation: 'PROTECTED_BY',
      criticality: 'optional',
      redundancy: null,
      redundancy_group: null,
      trigger_condition: null,
      dependency_scope: null,
      metadata: {},
    },
  ],
};

describe('extractFacets', () => {
  it('orders canonical layers first and preserves unknown layers without dropping them', () => {
    const facets = extractFacets(SAMPLE_SNAPSHOT);
    expect(facets.layers).toEqual(['software', 'deployment', 'infrastructure', 'custom_layer']);
    expect(CANONICAL_LAYERS).toContain('software');
    expect(facets.environments).toEqual(['dev', 'prod', UNSCOPED_VALUE]);
    expect(facets.domains).toEqual(['finops', 'ops', UNSCOPED_VALUE]);
  });
});

describe('filterSnapshot', () => {
  it('returns all nodes and edges when filters are empty', () => {
    const filtered = filterSnapshot(SAMPLE_SNAPSHOT, createEmptyFilters());
    expect(filtered.nodes).toHaveLength(5);
    expect(filtered.edges).toHaveLength(3);
  });

  it('filters by layer and drops edges whose endpoints are hidden', () => {
    const filters: GraphFilters = {
      layers: new Set(['deployment', 'infrastructure']),
      environments: new Set(),
      domains: new Set(),
    };
    const filtered = filterSnapshot(SAMPLE_SNAPSHOT, filters);
    expect(filtered.nodes.map((n) => n.canonical_key)).toEqual([
      'deployment:billing-prod',
      'deployment:billing-dev',
      'infra:waf:global-waf',
    ]);
    // DEPLOYED_AS from software -> deployment is dropped
    expect(filtered.edges).toHaveLength(2);
    expect(filtered.edges.every((e) => e.relation === 'PROTECTED_BY')).toBe(true);
  });

  it('filters by environment including unscoped nodes', () => {
    const filters: GraphFilters = {
      layers: new Set(),
      environments: new Set(['prod', UNSCOPED_VALUE]),
      domains: new Set(),
    };
    const filtered = filterSnapshot(SAMPLE_SNAPSHOT, filters);
    expect(filtered.nodes.some((n) => n.canonical_key === 'deployment:billing-dev')).toBe(false);
    expect(filtered.nodes.some((n) => n.canonical_key === 'infra:waf:global-waf')).toBe(true);
    expect(filtered.edges).toHaveLength(2);
  });

  it('filters by domain', () => {
    const filters: GraphFilters = {
      layers: new Set(),
      environments: new Set(),
      domains: new Set(['ops']),
    };
    const filtered = filterSnapshot(SAMPLE_SNAPSHOT, filters);
    expect(filtered.nodes).toHaveLength(1);
    expect(filtered.nodes[0].canonical_key).toBe('custom:thing:alpha');
    expect(filtered.edges).toHaveLength(0);
  });
});

describe('searchNodes', () => {
  it('matches case-insensitively across name, canonical_key, node_kind, environment, and domain', () => {
    expect(searchNodes(SAMPLE_SNAPSHOT.nodes, 'WAF').map((n) => n.canonical_key)).toEqual([
      'infra:waf:global-waf',
    ]);
    expect(searchNodes(SAMPLE_SNAPSHOT.nodes, 'finops')).toHaveLength(3);
    expect(searchNodes(SAMPLE_SNAPSHOT.nodes, '   ')).toEqual([]);
  });
});

describe('toCytoscapeElements', () => {
  it('maps 100% of nodes and edges and handles cycles safely', () => {
    const cyclic: CanonicalSnapshot = {
      format_version: 1,
      nodes: [
        {
          canonical_key: 'a',
          layer: 'software',
          node_kind: 'app',
          name: 'A',
          domain: null,
          version: '1.0',
          ecosystem: null,
          environment: null,
          metadata: {},
        },
        {
          canonical_key: 'b',
          layer: 'software',
          node_kind: 'app',
          name: 'B',
          domain: null,
          version: null,
          ecosystem: null,
          environment: null,
          metadata: {},
        },
      ],
      edges: [
        {
          source_key: 'a',
          target_key: 'b',
          relation: 'DEPENDS_ON',
          criticality: 'required',
          redundancy: null,
          redundancy_group: null,
          trigger_condition: null,
          dependency_scope: null,
          metadata: {},
        },
        {
          source_key: 'b',
          target_key: 'a',
          relation: 'DEPENDS_ON',
          criticality: 'required',
          redundancy: null,
          redundancy_group: null,
          trigger_condition: null,
          dependency_scope: null,
          metadata: {},
        },
      ],
    };

    const elements = toCytoscapeElements(cyclic.nodes, cyclic.edges);
    expect(elements).toHaveLength(4);
    expect(elements[0].data.label).toBe('A@1.0');
    expect(elements[1].data.label).toBe('B');
    expect(elements[2].data.id).not.toBe(elements[3].data.id);
    expect(layerColor('software')).toBeTruthy();
    expect(layerColor('unknown_custom')).toBeTruthy();
  });
});

describe('getNeighborSummary', () => {
  it('returns incoming and outgoing edges with resolved neighbors', () => {
    const summary = getNeighborSummary(SAMPLE_SNAPSHOT, 'deployment:billing-prod');
    expect(summary.incoming).toHaveLength(1);
    expect(summary.incoming[0].neighbor?.canonical_key).toBe('app:billing@1.0.0');
    expect(summary.outgoing).toHaveLength(1);
    expect(summary.outgoing[0].neighbor?.canonical_key).toBe('infra:waf:global-waf');
  });
});
