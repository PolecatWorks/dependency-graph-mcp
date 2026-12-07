export interface SnapshotNode {
  canonical_key: string;
  layer: string;
  node_kind: string;
  name: string;
  domain: string | null;
  version: string | null;
  ecosystem: string | null;
  environment: string | null;
  metadata: Record<string, unknown>;
}

export interface SnapshotEdge {
  source_key: string;
  target_key: string;
  relation: string;
  criticality: string;
  redundancy: string | null;
  redundancy_group: string | null;
  trigger_condition: string | null;
  dependency_scope: string | null;
  metadata: Record<string, unknown>;
}

export interface CanonicalSnapshot {
  format_version: number;
  nodes: SnapshotNode[];
  edges: SnapshotEdge[];
}

export type LayoutMode = 'hierarchical' | 'force';

export interface GraphFilters {
  layers: Set<string>;
  environments: Set<string>;
  domains: Set<string>;
}

export interface GraphFacets {
  layers: string[];
  environments: string[];
  domains: string[];
}

export interface FilteredGraph {
  nodes: SnapshotNode[];
  edges: SnapshotEdge[];
}

export interface NeighborLink {
  edge: SnapshotEdge;
  neighbor: SnapshotNode | null;
}

export interface NeighborSummary {
  incoming: NeighborLink[];
  outgoing: NeighborLink[];
}

export type Selection =
  | { kind: 'node'; node: SnapshotNode }
  | { kind: 'edge'; edge: SnapshotEdge }
  | null;
