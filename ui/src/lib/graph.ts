import type { ElementDefinition } from 'cytoscape';
import type {
  CanonicalSnapshot,
  FilteredGraph,
  GraphFacets,
  GraphFilters,
  NeighborSummary,
  SnapshotEdge,
  SnapshotNode,
} from './types';

export const CANONICAL_LAYERS = [
  'software',
  'deployment',
  'infrastructure',
  'data',
  'processing',
  'event',
] as const;

export const UNSCOPED_VALUE = '__unscoped__';

const LAYER_COLORS: Record<string, string> = {
  software: '#3b82f6',
  deployment: '#8b5cf6',
  infrastructure: '#f59e0b',
  data: '#10b981',
  processing: '#ec4899',
  event: '#06b6d4',
};

const FALLBACK_LAYER_COLOR = '#64748b';

export function layerColor(layer: string): string {
  return LAYER_COLORS[layer] ?? FALLBACK_LAYER_COLOR;
}

export function formatFacetLabel(value: string): string {
  return value === UNSCOPED_VALUE ? '(unscoped / shared)' : value;
}

export function createEmptyFilters(): GraphFilters {
  return {
    layers: new Set(),
    environments: new Set(),
    domains: new Set(),
  };
}

export function hasActiveFilters(filters: GraphFilters): boolean {
  return (
    filters.layers.size > 0 ||
    filters.environments.size > 0 ||
    filters.domains.size > 0
  );
}

export function extractFacets(snapshot: CanonicalSnapshot): GraphFacets {
  const layerSet = new Set<string>();
  const envSet = new Set<string>();
  const domainSet = new Set<string>();

  for (const node of snapshot.nodes) {
    layerSet.add(node.layer);
    envSet.add(node.environment ?? UNSCOPED_VALUE);
    domainSet.add(node.domain ?? UNSCOPED_VALUE);
  }

  const canonicalOrder = new Map<string, number>(
    CANONICAL_LAYERS.map((layer, index) => [layer, index]),
  );

  const layers = Array.from(layerSet).sort((a, b) => {
    const idxA = canonicalOrder.get(a);
    const idxB = canonicalOrder.get(b);
    if (idxA !== undefined && idxB !== undefined) return idxA - idxB;
    if (idxA !== undefined) return -1;
    if (idxB !== undefined) return 1;
    return a.localeCompare(b);
  });

  const sortWithUnscopedLast = (values: Set<string>): string[] =>
    Array.from(values).sort((a, b) => {
      if (a === UNSCOPED_VALUE) return 1;
      if (b === UNSCOPED_VALUE) return -1;
      return a.localeCompare(b);
    });

  return {
    layers,
    environments: sortWithUnscopedLast(envSet),
    domains: sortWithUnscopedLast(domainSet),
  };
}

export function filterSnapshot(
  snapshot: CanonicalSnapshot,
  filters: GraphFilters,
): FilteredGraph {
  const nodes = snapshot.nodes.filter((node) => {
    if (filters.layers.size > 0 && !filters.layers.has(node.layer)) {
      return false;
    }
    const envVal = node.environment ?? UNSCOPED_VALUE;
    if (filters.environments.size > 0 && !filters.environments.has(envVal)) {
      return false;
    }
    const domainVal = node.domain ?? UNSCOPED_VALUE;
    if (filters.domains.size > 0 && !filters.domains.has(domainVal)) {
      return false;
    }
    return true;
  });

  const visibleKeys = new Set(nodes.map((node) => node.canonical_key));
  const edges = snapshot.edges.filter(
    (edge) => visibleKeys.has(edge.source_key) && visibleKeys.has(edge.target_key),
  );

  return { nodes, edges };
}

export function searchNodes(nodes: SnapshotNode[], query: string): SnapshotNode[] {
  const needle = query.trim().toLowerCase();
  if (needle.length === 0) {
    return [];
  }

  return nodes.filter((node) => {
    const haystacks = [
      node.name,
      node.canonical_key,
      node.node_kind,
      node.layer,
      node.environment ?? '',
      node.domain ?? '',
    ];
    return haystacks.some((h) => h.toLowerCase().includes(needle));
  });
}

export function toCytoscapeElements(
  nodes: SnapshotNode[],
  edges: SnapshotEdge[],
): ElementDefinition[] {
  const nodeElements: ElementDefinition[] = nodes.map((node) => ({
    group: 'nodes',
    data: {
      id: node.canonical_key,
      label: node.version ? `${node.name}@${node.version}` : node.name,
      layer: node.layer,
      node_kind: node.node_kind,
      environment: node.environment ?? '',
      color: layerColor(node.layer),
      raw: node,
    },
  }));

  const edgeElements: ElementDefinition[] = edges.map((edge, index) => ({
    group: 'edges',
    data: {
      id: `${edge.source_key}::${edge.relation}::${edge.target_key}::${index}`,
      source: edge.source_key,
      target: edge.target_key,
      label: edge.relation,
      criticality: edge.criticality,
      raw: edge,
    },
  }));

  return [...nodeElements, ...edgeElements];
}

export function getNeighborSummary(
  snapshot: CanonicalSnapshot,
  canonicalKey: string,
): NeighborSummary {
  const nodeByKey = new Map<string, SnapshotNode>(
    snapshot.nodes.map((node) => [node.canonical_key, node]),
  );

  const incoming = snapshot.edges
    .filter((edge) => edge.target_key === canonicalKey)
    .map((edge) => ({
      edge,
      neighbor: nodeByKey.get(edge.source_key) ?? null,
    }));

  const outgoing = snapshot.edges
    .filter((edge) => edge.source_key === canonicalKey)
    .map((edge) => ({
      edge,
      neighbor: nodeByKey.get(edge.target_key) ?? null,
    }));

  return { incoming, outgoing };
}
