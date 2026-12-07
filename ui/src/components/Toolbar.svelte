<script lang="ts">
  import type { LayoutMode, SnapshotNode } from '../lib/types';
  import { layerColor, searchNodes } from '../lib/graph';

  interface Props {
    layoutMode: LayoutMode;
    visibleNodeCount: number;
    totalNodeCount: number;
    visibleEdgeCount: number;
    totalEdgeCount: number;
    visibleNodes: SnapshotNode[];
    loading: boolean;
    lastUpdated: Date | null;
    sidebarOpen: boolean;
    onToggleSidebar: () => void;
    onLayoutChange: (mode: LayoutMode) => void;
    onFocusNode: (canonicalKey: string) => void;
    onZoomIn: () => void;
    onZoomOut: () => void;
    onFit: () => void;
    onRefresh: () => void;
  }

  let {
    layoutMode,
    visibleNodeCount,
    totalNodeCount,
    visibleEdgeCount,
    totalEdgeCount,
    visibleNodes,
    loading,
    lastUpdated,
    sidebarOpen,
    onToggleSidebar,
    onLayoutChange,
    onFocusNode,
    onZoomIn,
    onZoomOut,
    onFit,
    onRefresh,
  }: Props = $props();

  let searchQuery = $state('');
  let searchFocused = $state(false);

  const matches = $derived(searchNodes(visibleNodes, searchQuery).slice(0, 12));

  function handleSelectMatch(node: SnapshotNode) {
    onFocusNode(node.canonical_key);
    searchQuery = '';
    searchFocused = false;
  }

  function handleSearchKeydown(event: KeyboardEvent) {
    if (event.key === 'Enter' && matches.length > 0) {
      handleSelectMatch(matches[0]);
    } else if (event.key === 'Escape') {
      searchFocused = false;
    }
  }

  function formatTime(d: Date | null): string {
    if (!d) return 'never';
    return d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' });
  }
</script>

<header class="toolbar">
  <div class="group left">
    <button
      class="icon-btn"
      class:active={sidebarOpen}
      onclick={onToggleSidebar}
      title="Toggle filters sidebar"
      aria-label="Toggle filters sidebar"
    >
      ☰
    </button>
    <div class="brand">
      <span class="brand-dot"></span>
      <span class="brand-title">Dependency Graph</span>
    </div>
    <div class="stats" title="Visible / Total">
      <span><strong>{visibleNodeCount}</strong>/{totalNodeCount} nodes</span>
      <span class="sep">·</span>
      <span><strong>{visibleEdgeCount}</strong>/{totalEdgeCount} edges</span>
    </div>
  </div>

  <div class="group center">
    <div class="search-wrap">
      <input
        type="search"
        class="search-input"
        placeholder="Search nodes by name, key, kind, env..."
        bind:value={searchQuery}
        onfocus={() => (searchFocused = true)}
        onblur={() => setTimeout(() => (searchFocused = false), 150)}
        onkeydown={handleSearchKeydown}
      />
      {#if searchFocused && searchQuery.trim().length > 0}
        <div class="search-dropdown">
          {#if matches.length === 0}
            <div class="search-empty">No matching visible nodes</div>
          {:else}
            {#each matches as node (node.canonical_key)}
              <button
                class="search-item"
                onmousedown={(e) => {
                  e.preventDefault();
                  handleSelectMatch(node);
                }}
              >
                <span class="swatch" style="background:{layerColor(node.layer)}"></span>
                <span class="item-main">
                  <span class="item-name">{node.name}</span>
                  <span class="item-key">{node.canonical_key}</span>
                </span>
                <span class="item-badge">{node.layer}</span>
              </button>
            {/each}
          {/if}
        </div>
      {/if}
    </div>
  </div>

  <div class="group right">
    <div class="segmented" role="group" aria-label="Graph layout">
      <button
        class:active={layoutMode === 'hierarchical'}
        onclick={() => onLayoutChange('hierarchical')}
      >
        Hierarchical
      </button>
      <button
        class:active={layoutMode === 'force'}
        onclick={() => onLayoutChange('force')}
      >
        Force
      </button>
    </div>

    <div class="zoom-group" role="group" aria-label="Zoom controls">
      <button class="icon-btn" onclick={onZoomOut} title="Zoom out">−</button>
      <button class="icon-btn" onclick={onFit} title="Fit graph to view">Fit</button>
      <button class="icon-btn" onclick={onZoomIn} title="Zoom in">+</button>
    </div>

    <button class="refresh-btn" onclick={onRefresh} disabled={loading} title="Refresh snapshot">
      {loading ? 'Loading…' : '↻ Refresh'}
    </button>
    <span class="updated" title="Last snapshot fetch">{formatTime(lastUpdated)}</span>
  </div>
</header>

<style>
  .toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    height: 48px;
    padding: 0 12px;
    background: var(--bg-panel);
    border-bottom: 1px solid var(--border);
    z-index: 20;
  }

  .group {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .center {
    flex: 1;
    max-width: 420px;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 600;
    letter-spacing: -0.01em;
    white-space: nowrap;
  }

  .brand-dot {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 0 8px var(--accent);
  }

  .stats {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--text-secondary);
    padding: 3px 8px;
    background: var(--bg-panel-alt);
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    white-space: nowrap;
  }

  .stats strong {
    color: var(--text-primary);
  }

  .sep {
    color: var(--text-muted);
  }

  .search-wrap {
    position: relative;
    width: 100%;
  }

  .search-input {
    width: 100%;
    height: 30px;
    padding: 0 10px;
    background: var(--bg-app);
    border: 1px solid var(--border);
    border-radius: 6px;
    outline: none;
  }

  .search-input:focus {
    border-color: var(--accent);
  }

  .search-dropdown {
    position: absolute;
    top: 34px;
    left: 0;
    right: 0;
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: 8px;
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.45);
    max-height: 320px;
    overflow-y: auto;
    z-index: 40;
  }

  .search-empty {
    padding: 10px 12px;
    color: var(--text-muted);
  }

  .search-item {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 7px 10px;
    background: transparent;
    border: none;
    border-bottom: 1px solid var(--border-subtle);
    text-align: left;
  }

  .search-item:last-child {
    border-bottom: none;
  }

  .search-item:hover {
    background: var(--bg-hover);
  }

  .swatch {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .item-main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
  }

  .item-name {
    font-weight: 500;
    color: var(--text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .item-key {
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .item-badge {
    font-size: 11px;
    color: var(--text-secondary);
    padding: 2px 6px;
    background: var(--bg-app);
    border-radius: 4px;
  }

  .segmented,
  .zoom-group {
    display: inline-flex;
    background: var(--bg-app);
    border: 1px solid var(--border);
    border-radius: 6px;
    overflow: hidden;
  }

  .segmented button,
  .zoom-group .icon-btn {
    border: none;
    background: transparent;
    padding: 5px 10px;
    color: var(--text-secondary);
    border-right: 1px solid var(--border-subtle);
  }

  .segmented button:last-child,
  .zoom-group .icon-btn:last-child {
    border-right: none;
  }

  .segmented button.active {
    background: var(--accent-strong);
    color: #fff;
    font-weight: 500;
  }

  .icon-btn {
    height: 30px;
    min-width: 30px;
    padding: 0 8px;
    background: var(--bg-app);
    border: 1px solid var(--border);
    border-radius: 6px;
    color: var(--text-secondary);
  }

  .icon-btn:hover,
  .segmented button:hover:not(.active) {
    background: var(--bg-hover);
    color: var(--text-primary);
  }

  .icon-btn.active {
    border-color: var(--accent);
    color: var(--accent);
  }

  .refresh-btn {
    height: 30px;
    padding: 0 10px;
    background: var(--bg-panel-alt);
    border: 1px solid var(--border);
    border-radius: 6px;
    color: var(--text-primary);
    white-space: nowrap;
  }

  .refresh-btn:hover:not(:disabled) {
    border-color: var(--accent);
    color: var(--accent);
  }

  .refresh-btn:disabled {
    opacity: 0.6;
    cursor: wait;
  }

  .updated {
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--text-muted);
    white-space: nowrap;
  }
</style>
