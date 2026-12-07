<script lang="ts">
  import { onMount } from 'svelte';
  import { fetchSnapshot } from './lib/api';
  import {
    createEmptyFilters,
    extractFacets,
    filterSnapshot,
    hasActiveFilters,
  } from './lib/graph';
  import type { CanonicalSnapshot, GraphFilters, LayoutMode, Selection } from './lib/types';
  import Toolbar from './components/Toolbar.svelte';
  import FilterSidebar from './components/FilterSidebar.svelte';
  import GraphCanvas from './components/GraphCanvas.svelte';
  import InspectorPanel from './components/InspectorPanel.svelte';
  import StatusOverlay from './components/StatusOverlay.svelte';

  let snapshot = $state<CanonicalSnapshot | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let lastUpdated = $state<Date | null>(null);

  let layoutMode = $state<LayoutMode>('hierarchical');
  let filters = $state<GraphFilters>(createEmptyFilters());
  let selection = $state<Selection>(null);
  let sidebarOpen = $state(true);

  let canvasRef: GraphCanvas | undefined = $state(undefined);

  const facets = $derived(
    snapshot ? extractFacets(snapshot) : { layers: [], environments: [], domains: [] },
  );

  const filtered = $derived(
    snapshot ? filterSnapshot(snapshot, filters) : { nodes: [], edges: [] },
  );

  const filtersActive = $derived(hasActiveFilters(filters));

  async function loadSnapshot() {
    loading = true;
    error = null;
    try {
      const data = await fetchSnapshot();
      snapshot = data;
      lastUpdated = new Date();
      // Clear stale selection if it no longer exists in the refreshed snapshot
      if (selection?.kind === 'node') {
        const selectedKey = selection.node.canonical_key;
        const stillExists = data.nodes.find((n) => n.canonical_key === selectedKey);
        selection = stillExists ? { kind: 'node', node: stillExists } : null;
      } else if (selection?.kind === 'edge') {
        selection = null;
      }
    } catch (err) {
      error = err instanceof Error ? err.message : String(err);
    } finally {
      loading = false;
    }
  }

  function toggleSet(set: Set<string>, value: string): Set<string> {
    const next = new Set(set);
    if (next.has(value)) {
      next.delete(value);
    } else {
      next.add(value);
    }
    return next;
  }

  function handleToggleLayer(layer: string) {
    filters = { ...filters, layers: toggleSet(filters.layers, layer) };
  }

  function handleToggleEnvironment(env: string) {
    filters = { ...filters, environments: toggleSet(filters.environments, env) };
  }

  function handleToggleDomain(domain: string) {
    filters = { ...filters, domains: toggleSet(filters.domains, domain) };
  }

  function handleResetFilters() {
    filters = createEmptyFilters();
  }

  function handleFocusNode(canonicalKey: string) {
    canvasRef?.focusNode(canonicalKey);
  }

  onMount(() => {
    void loadSnapshot();
  });
</script>

<div class="shell">
  <Toolbar
    {layoutMode}
    visibleNodeCount={filtered.nodes.length}
    totalNodeCount={snapshot?.nodes.length ?? 0}
    visibleEdgeCount={filtered.edges.length}
    totalEdgeCount={snapshot?.edges.length ?? 0}
    visibleNodes={filtered.nodes}
    {loading}
    {lastUpdated}
    {sidebarOpen}
    onToggleSidebar={() => (sidebarOpen = !sidebarOpen)}
    onLayoutChange={(mode) => (layoutMode = mode)}
    onFocusNode={handleFocusNode}
    onZoomIn={() => canvasRef?.zoomIn()}
    onZoomOut={() => canvasRef?.zoomOut()}
    onFit={() => canvasRef?.fitView()}
    onRefresh={() => void loadSnapshot()}
  />

  <div class="workspace">
    {#if sidebarOpen}
      <FilterSidebar
        {facets}
        {filters}
        onToggleLayer={handleToggleLayer}
        onToggleEnvironment={handleToggleEnvironment}
        onToggleDomain={handleToggleDomain}
        onReset={handleResetFilters}
      />
    {/if}

    <main class="stage">
      <GraphCanvas
        bind:this={canvasRef}
        nodes={filtered.nodes}
        edges={filtered.edges}
        {layoutMode}
        onSelect={(sel) => (selection = sel)}
      />

      <StatusOverlay
        {loading}
        {error}
        totalNodeCount={snapshot?.nodes.length ?? 0}
        visibleNodeCount={filtered.nodes.length}
        hasFilters={filtersActive}
        onRetry={() => void loadSnapshot()}
        onResetFilters={handleResetFilters}
      />
    </main>

    <InspectorPanel
      {selection}
      {snapshot}
      onClose={() => (selection = null)}
      onNavigateNode={handleFocusNode}
    />
  </div>
</div>

<style>
  .shell {
    display: flex;
    flex-direction: column;
    width: 100%;
    height: 100%;
    overflow: hidden;
  }

  .workspace {
    display: flex;
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }

  .stage {
    position: relative;
    flex: 1;
    min-width: 0;
    height: 100%;
  }
</style>
