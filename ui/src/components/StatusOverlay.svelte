<script lang="ts">
  interface Props {
    loading: boolean;
    error: string | null;
    totalNodeCount: number;
    visibleNodeCount: number;
    hasFilters: boolean;
    onRetry: () => void;
    onResetFilters: () => void;
  }

  let {
    loading,
    error,
    totalNodeCount,
    visibleNodeCount,
    hasFilters,
    onRetry,
    onResetFilters,
  }: Props = $props();
</script>

{#if loading && totalNodeCount === 0}
  <div class="overlay">
    <div class="card">
      <div class="spinner"></div>
      <h3>Loading graph snapshot…</h3>
      <p>Fetching live topology via same-origin proxy.</p>
    </div>
  </div>
{:else if error && totalNodeCount === 0}
  <div class="overlay">
    <div class="card error">
      <h3>Could not load graph snapshot</h3>
      <p class="detail">{error}</p>
      <p class="hint">Ensure the Rust backend is running (<code>make dev</code>) and retry.</p>
      <button class="primary-btn" onclick={onRetry}>Retry</button>
    </div>
  </div>
{:else if !loading && !error && totalNodeCount === 0}
  <div class="overlay">
    <div class="card">
      <h3>Graph is empty</h3>
      <p>
        The backend returned 0 nodes. Seed a reference scenario with
        <code>make scenario-seed</code> and refresh.
      </p>
      <button class="primary-btn" onclick={onRetry}>Refresh</button>
    </div>
  </div>
{:else if !loading && totalNodeCount > 0 && visibleNodeCount === 0 && hasFilters}
  <div class="overlay">
    <div class="card">
      <h3>No nodes match current filters</h3>
      <p>Adjust or reset your layer, environment, or domain filters to view the graph.</p>
      <button class="primary-btn" onclick={onResetFilters}>Reset Filters</button>
    </div>
  </div>
{/if}

{#if error && totalNodeCount > 0}
  <div class="banner">
    <span>Refresh failed: {error}</span>
    <button class="banner-btn" onclick={onRetry}>Retry</button>
  </div>
{/if}

<style>
  .overlay {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    pointer-events: none;
    z-index: 10;
  }

  .card {
    pointer-events: auto;
    max-width: 420px;
    padding: 20px 24px;
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: 10px;
    box-shadow: 0 14px 36px rgba(0, 0, 0, 0.45);
    text-align: center;
  }

  .card.error {
    border-color: var(--danger);
  }

  .card h3 {
    margin: 0 0 8px 0;
    font-size: 15px;
  }

  .card p {
    margin: 0 0 14px 0;
    color: var(--text-secondary);
    line-height: 1.45;
  }

  .detail {
    font-family: var(--font-mono);
    font-size: 11.5px;
    color: var(--danger) !important;
    background: var(--danger-bg);
    padding: 8px 10px;
    border-radius: 6px;
    word-break: break-word;
  }

  .hint {
    font-size: 12px;
  }

  code {
    font-family: var(--font-mono);
    background: var(--bg-app);
    padding: 2px 5px;
    border-radius: 4px;
    color: var(--accent);
  }

  .primary-btn {
    padding: 7px 16px;
    background: var(--accent-strong);
    border: none;
    border-radius: 6px;
    color: #fff;
    font-weight: 500;
  }

  .primary-btn:hover {
    background: var(--accent);
    color: #0f172a;
  }

  .spinner {
    width: 24px;
    height: 24px;
    margin: 0 auto 12px auto;
    border: 3px solid var(--border);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .banner {
    position: absolute;
    top: 10px;
    left: 50%;
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 14px;
    background: #3b1720;
    border: 1px solid var(--danger);
    border-radius: 8px;
    color: #fecaca;
    z-index: 15;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.4);
  }

  .banner-btn {
    padding: 4px 10px;
    background: var(--danger);
    color: #0f172a;
    border: none;
    border-radius: 4px;
    font-weight: 600;
  }
</style>
