<script lang="ts">
  import type { CanonicalSnapshot, Selection } from '../lib/types';
  import { getNeighborSummary, layerColor } from '../lib/graph';

  interface Props {
    selection: Selection;
    snapshot: CanonicalSnapshot | null;
    onClose: () => void;
    onNavigateNode: (canonicalKey: string) => void;
  }

  let { selection, snapshot, onClose, onNavigateNode }: Props = $props();

  const neighbors = $derived(
    selection?.kind === 'node' && snapshot
      ? getNeighborSummary(snapshot, selection.node.canonical_key)
      : null,
  );
</script>

{#if selection}
  <aside class="inspector">
    <div class="header">
      <div class="header-title">
        {#if selection.kind === 'node'}
          <span class="swatch" style="background:{layerColor(selection.node.layer)}"></span>
          <h2>{selection.node.name}</h2>
        {:else}
          <h2>{selection.edge.relation}</h2>
        {/if}
      </div>
      <button class="close-btn" onclick={onClose} aria-label="Close inspector">✕</button>
    </div>

    <div class="body">
      {#if selection.kind === 'node'}
        {@const node = selection.node}
        <dl class="kv">
          <dt>Canonical Key</dt>
          <dd class="mono">{node.canonical_key}</dd>
          <dt>Layer</dt>
          <dd>{node.layer}</dd>
          <dt>Kind</dt>
          <dd>{node.node_kind}</dd>
          <dt>Environment</dt>
          <dd>{node.environment ?? '—'}</dd>
          <dt>Domain</dt>
          <dd>{node.domain ?? '—'}</dd>
          {#if node.version}
            <dt>Version</dt>
            <dd class="mono">{node.version}</dd>
          {/if}
          {#if node.ecosystem}
            <dt>Ecosystem</dt>
            <dd>{node.ecosystem}</dd>
          {/if}
        </dl>

        {#if Object.keys(node.metadata).length > 0}
          <section class="block">
            <h3>Metadata</h3>
            <pre class="json">{JSON.stringify(node.metadata, null, 2)}</pre>
          </section>
        {/if}

        {#if neighbors}
          <section class="block">
            <h3>Outgoing ({neighbors.outgoing.length})</h3>
            {#if neighbors.outgoing.length === 0}
              <p class="muted">No outgoing edges</p>
            {:else}
              <ul class="rel-list">
                {#each neighbors.outgoing as item, i (item.edge.target_key + item.edge.relation + i)}
                  <li>
                    <button
                      class="rel-btn"
                      onclick={() => onNavigateNode(item.edge.target_key)}
                    >
                      <span class="rel-tag">{item.edge.relation}</span>
                      <span class="rel-target">
                        {item.neighbor?.name ?? item.edge.target_key}
                      </span>
                    </button>
                  </li>
                {/each}
              </ul>
            {/if}
          </section>

          <section class="block">
            <h3>Incoming ({neighbors.incoming.length})</h3>
            {#if neighbors.incoming.length === 0}
              <p class="muted">No incoming edges</p>
            {:else}
              <ul class="rel-list">
                {#each neighbors.incoming as item, i (item.edge.source_key + item.edge.relation + i)}
                  <li>
                    <button
                      class="rel-btn"
                      onclick={() => onNavigateNode(item.edge.source_key)}
                    >
                      <span class="rel-target">
                        {item.neighbor?.name ?? item.edge.source_key}
                      </span>
                      <span class="rel-tag">{item.edge.relation}</span>
                    </button>
                  </li>
                {/each}
              </ul>
            {/if}
          </section>
        {/if}
      {:else}
        {@const edge = selection.edge}
        <dl class="kv">
          <dt>Relation</dt>
          <dd class="mono">{edge.relation}</dd>
          <dt>Source</dt>
          <dd>
            <button class="inline-link mono" onclick={() => onNavigateNode(edge.source_key)}>
              {edge.source_key}
            </button>
          </dd>
          <dt>Target</dt>
          <dd>
            <button class="inline-link mono" onclick={() => onNavigateNode(edge.target_key)}>
              {edge.target_key}
            </button>
          </dd>
          <dt>Criticality</dt>
          <dd>{edge.criticality}</dd>
          {#if edge.redundancy}
            <dt>Redundancy</dt>
            <dd>{edge.redundancy}</dd>
          {/if}
          {#if edge.redundancy_group}
            <dt>Redundancy Group</dt>
            <dd class="mono">{edge.redundancy_group}</dd>
          {/if}
          {#if edge.trigger_condition}
            <dt>Trigger Condition</dt>
            <dd>{edge.trigger_condition}</dd>
          {/if}
          {#if edge.dependency_scope}
            <dt>Dependency Scope</dt>
            <dd>{edge.dependency_scope}</dd>
          {/if}
        </dl>

        {#if Object.keys(edge.metadata).length > 0}
          <section class="block">
            <h3>Metadata</h3>
            <pre class="json">{JSON.stringify(edge.metadata, null, 2)}</pre>
          </section>
        {/if}
      {/if}
    </div>
  </aside>
{/if}

<style>
  .inspector {
    width: 320px;
    flex-shrink: 0;
    background: var(--bg-panel);
    border-left: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 12px 14px;
    border-bottom: 1px solid var(--border);
  }

  .header-title {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .header h2 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .swatch {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .close-btn {
    background: transparent;
    border: none;
    color: var(--text-secondary);
    padding: 4px 6px;
    border-radius: 4px;
  }

  .close-btn:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }

  .body {
    flex: 1;
    overflow-y: auto;
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .kv {
    margin: 0;
    display: grid;
    grid-template-columns: 108px 1fr;
    gap: 6px 10px;
    align-items: baseline;
  }

  .kv dt {
    font-size: 11px;
    color: var(--text-muted);
    text-transform: uppercase;
    letter-spacing: 0.03em;
  }

  .kv dd {
    margin: 0;
    word-break: break-word;
    color: var(--text-primary);
  }

  .mono {
    font-family: var(--font-mono);
    font-size: 11.5px;
  }

  .block h3 {
    margin: 0 0 8px 0;
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--text-muted);
  }

  .json {
    margin: 0;
    padding: 10px;
    background: var(--bg-app);
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    font-family: var(--font-mono);
    font-size: 11px;
    overflow-x: auto;
    color: #cbd5e1;
  }

  .muted {
    margin: 0;
    color: var(--text-muted);
    font-size: 12px;
  }

  .rel-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .rel-btn {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    width: 100%;
    padding: 6px 8px;
    background: var(--bg-panel-alt);
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    text-align: left;
  }

  .rel-btn:hover {
    border-color: var(--accent);
    background: var(--bg-hover);
  }

  .rel-tag {
    font-family: var(--font-mono);
    font-size: 10.5px;
    color: var(--accent);
    flex-shrink: 0;
  }

  .rel-target {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .inline-link {
    background: transparent;
    border: none;
    padding: 0;
    color: var(--accent);
    text-align: left;
    word-break: break-all;
  }

  .inline-link:hover {
    text-decoration: underline;
  }
</style>
