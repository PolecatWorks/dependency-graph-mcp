<script lang="ts">
  import type { GraphFacets, GraphFilters } from '../lib/types';
  import { formatFacetLabel, hasActiveFilters, layerColor } from '../lib/graph';

  interface Props {
    facets: GraphFacets;
    filters: GraphFilters;
    onToggleLayer: (layer: string) => void;
    onToggleEnvironment: (env: string) => void;
    onToggleDomain: (domain: string) => void;
    onReset: () => void;
  }

  let {
    facets,
    filters,
    onToggleLayer,
    onToggleEnvironment,
    onToggleDomain,
    onReset,
  }: Props = $props();

  const active = $derived(hasActiveFilters(filters));
</script>

<aside class="sidebar">
  <div class="sidebar-header">
    <span class="title">Filters</span>
    {#if active}
      <button class="reset-link" onclick={onReset}>Reset all</button>
    {/if}
  </div>

  <section class="section">
    <h3>Layers</h3>
    {#if facets.layers.length === 0}
      <p class="empty">No layers loaded</p>
    {:else}
      <div class="chip-list">
        {#each facets.layers as layer (layer)}
          {@const selected = filters.layers.has(layer)}
          <button
            class="chip"
            class:selected
            onclick={() => onToggleLayer(layer)}
          >
            <span class="dot" style="background:{layerColor(layer)}"></span>
            <span>{layer}</span>
          </button>
        {/each}
      </div>
    {/if}
  </section>

  <section class="section">
    <h3>Environments</h3>
    {#if facets.environments.length === 0}
      <p class="empty">No environments loaded</p>
    {:else}
      <div class="check-list">
        {#each facets.environments as env (env)}
          <label class="check-item">
            <input
              type="checkbox"
              checked={filters.environments.has(env)}
              onchange={() => onToggleEnvironment(env)}
            />
            <span>{formatFacetLabel(env)}</span>
          </label>
        {/each}
      </div>
    {/if}
  </section>

  <section class="section">
    <h3>Domains</h3>
    {#if facets.domains.length === 0}
      <p class="empty">No domains loaded</p>
    {:else}
      <div class="check-list">
        {#each facets.domains as domain (domain)}
          <label class="check-item">
            <input
              type="checkbox"
              checked={filters.domains.has(domain)}
              onchange={() => onToggleDomain(domain)}
            />
            <span>{formatFacetLabel(domain)}</span>
          </label>
        {/each}
      </div>
    {/if}
  </section>

  <section class="section legend">
    <h3>Edge Criticality</h3>
    <div class="legend-item">
      <span class="line solid"></span>
      <span>Required</span>
    </div>
    <div class="legend-item">
      <span class="line dashed"></span>
      <span>Optional</span>
    </div>
    <div class="legend-item">
      <span class="line redundant"></span>
      <span>Redundant</span>
    </div>
  </section>
</aside>

<style>
  .sidebar {
    width: 240px;
    flex-shrink: 0;
    background: var(--bg-panel-alt);
    border-right: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    overflow-y: auto;
    padding: 12px;
    gap: 16px;
  }

  .sidebar-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .title {
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    font-size: 11px;
    color: var(--text-secondary);
  }

  .reset-link {
    background: transparent;
    border: none;
    color: var(--accent);
    font-size: 12px;
    padding: 0;
  }

  .reset-link:hover {
    text-decoration: underline;
  }

  .section h3 {
    margin: 0 0 8px 0;
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--text-muted);
  }

  .empty {
    margin: 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .chip-list {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 8px;
    border-radius: 999px;
    background: var(--bg-panel);
    border: 1px solid var(--border);
    color: var(--text-secondary);
    font-size: 12px;
  }

  .chip:hover {
    border-color: var(--accent);
    color: var(--text-primary);
  }

  .chip.selected {
    background: rgba(56, 189, 248, 0.16);
    border-color: var(--accent);
    color: var(--text-primary);
  }

  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }

  .check-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .check-item {
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
    color: var(--text-secondary);
    user-select: none;
  }

  .check-item:hover {
    color: var(--text-primary);
  }

  .legend {
    margin-top: auto;
    padding-top: 12px;
    border-top: 1px solid var(--border-subtle);
  }

  .legend-item {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 5px;
    color: var(--text-secondary);
    font-size: 12px;
  }

  .line {
    width: 24px;
    height: 0;
  }

  .line.solid {
    border-top: 2px solid #94a3b8;
  }

  .line.dashed {
    border-top: 2px dashed #94a3b8;
  }

  .line.redundant {
    border-top: 2px solid #2dd4bf;
  }
</style>
