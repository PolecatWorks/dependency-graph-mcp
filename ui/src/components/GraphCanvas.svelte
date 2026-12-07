<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import cytoscape, { type Core, type LayoutOptions } from 'cytoscape';
  import dagre from 'cytoscape-dagre';
  import type { LayoutMode, Selection, SnapshotEdge, SnapshotNode } from '../lib/types';
  import { toCytoscapeElements } from '../lib/graph';

  cytoscape.use(dagre);

  interface Props {
    nodes: SnapshotNode[];
    edges: SnapshotEdge[];
    layoutMode: LayoutMode;
    onSelect: (selection: Selection) => void;
  }

  let { nodes, edges, layoutMode, onSelect }: Props = $props();

  let containerEl: HTMLDivElement | null = $state(null);
  let cy: Core | null = null;

  function buildLayoutOptions(mode: LayoutMode): LayoutOptions {
    if (mode === 'hierarchical') {
      return {
        name: 'dagre',
        rankDir: 'TB',
        nodeSep: 44,
        rankSep: 72,
        edgeSep: 18,
        padding: 36,
        animate: false,
      } as unknown as LayoutOptions;
    }
    return {
      name: 'cose',
      animate: false,
      padding: 36,
      idealEdgeLength: () => 110,
      nodeRepulsion: () => 8500,
      componentSpacing: 80,
      randomize: false,
    } as unknown as LayoutOptions;
  }

  function renderGraph(
    instance: Core,
    nextNodes: SnapshotNode[],
    nextEdges: SnapshotEdge[],
    mode: LayoutMode,
  ) {
    const elements = toCytoscapeElements(nextNodes, nextEdges);
    instance.batch(() => {
      instance.elements().remove();
      instance.add(elements);
    });

    if (elements.length > 0) {
      const layout = instance.layout(buildLayoutOptions(mode));
      layout.run();
      instance.fit(undefined, 36);
    }
  }

  onMount(() => {
    if (!containerEl) return;

    cy = cytoscape({
      container: containerEl,
      elements: [],
      minZoom: 0.1,
      maxZoom: 4,
      wheelSensitivity: 0.25,
      style: [
        {
          selector: 'node',
          style: {
            label: 'data(label)',
            'background-color': 'data(color)',
            color: '#f8fafc',
            'font-size': '11px',
            'font-weight': 500,
            'text-valign': 'bottom',
            'text-margin-y': 6,
            'text-background-color': '#0f172a',
            'text-background-opacity': 0.85,
            'text-background-padding': '2px',
            'text-background-shape': 'roundrectangle',
            width: 28,
            height: 28,
            'border-width': 2,
            'border-color': '#0f172a',
            shape: 'round-rectangle',
          },
        },
        {
          selector: 'node:selected',
          style: {
            'border-width': 3,
            'border-color': '#38bdf8',
            'overlay-color': '#38bdf8',
            'overlay-opacity': 0.18,
          },
        },
        {
          selector: 'edge',
          style: {
            width: 1.8,
            'line-color': '#64748b',
            'target-arrow-color': '#64748b',
            'target-arrow-shape': 'triangle',
            'curve-style': 'bezier',
            label: 'data(label)',
            'font-size': '9px',
            color: '#94a3b8',
            'text-rotation': 'autorotate',
            'text-background-color': '#0f172a',
            'text-background-opacity': 0.8,
            'text-background-padding': '2px',
          },
        },
        {
          selector: 'edge[criticality = "optional"]',
          style: {
            'line-style': 'dashed',
            'line-color': '#94a3b8',
            'target-arrow-color': '#94a3b8',
          },
        },
        {
          selector: 'edge[criticality = "redundant"]',
          style: {
            'line-color': '#2dd4bf',
            'target-arrow-color': '#2dd4bf',
            width: 2.2,
          },
        },
        {
          selector: 'edge:selected',
          style: {
            'line-color': '#38bdf8',
            'target-arrow-color': '#38bdf8',
            width: 3,
            color: '#e2e8f0',
          },
        },
      ],
    });

    cy.on('tap', 'node', (evt) => {
      const raw = evt.target.data('raw') as SnapshotNode | undefined;
      if (raw) {
        onSelect({ kind: 'node', node: raw });
      }
    });

    cy.on('dbltap', 'node', (evt) => {
      cy?.animate({
        center: { eles: evt.target },
        zoom: Math.max(cy.zoom(), 1.35),
        duration: 220,
      });
    });

    cy.on('tap', 'edge', (evt) => {
      const raw = evt.target.data('raw') as SnapshotEdge | undefined;
      if (raw) {
        onSelect({ kind: 'edge', edge: raw });
      }
    });

    cy.on('tap', (evt) => {
      if (evt.target === cy) {
        onSelect(null);
      }
    });

    renderGraph(cy, nodes, edges, layoutMode);
  });

  $effect(() => {
    // Track reactive props explicitly so updates trigger a clean re-render
    const currentNodes = nodes;
    const currentEdges = edges;
    const currentLayout = layoutMode;
    if (cy) {
      renderGraph(cy, currentNodes, currentEdges, currentLayout);
    }
  });

  onDestroy(() => {
    cy?.destroy();
    cy = null;
  });

  export function zoomIn() {
    if (!cy) return;
    cy.zoom({
      level: Math.min(cy.maxZoom(), cy.zoom() * 1.25),
      renderedPosition: { x: cy.width() / 2, y: cy.height() / 2 },
    });
  }

  export function zoomOut() {
    if (!cy) return;
    cy.zoom({
      level: Math.max(cy.minZoom(), cy.zoom() * 0.8),
      renderedPosition: { x: cy.width() / 2, y: cy.height() / 2 },
    });
  }

  export function fitView() {
    if (!cy) return;
    cy.fit(undefined, 36);
  }

  export function focusNode(canonicalKey: string) {
    if (!cy) return;
    const target = cy.getElementById(canonicalKey);
    if (target.length === 0) return;
    cy.elements().unselect();
    target.select();
    cy.animate({
      center: { eles: target },
      zoom: Math.max(cy.zoom(), 1.25),
      duration: 240,
    });
    const raw = target.data('raw') as SnapshotNode | undefined;
    if (raw) {
      onSelect({ kind: 'node', node: raw });
    }
  }
</script>

<div class="canvas" bind:this={containerEl}></div>

<style>
  .canvas {
    width: 100%;
    height: 100%;
    background:
      radial-gradient(circle at 1px 1px, rgba(148, 163, 184, 0.14) 1px, transparent 0)
        0 0 / 24px 24px,
      var(--bg-app);
  }
</style>
