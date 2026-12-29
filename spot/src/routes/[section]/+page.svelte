<script lang="ts">
  import EmptyState from "$lib/components/library/EmptyState.svelte";
  import PageHeader from "$lib/components/library/PageHeader.svelte";
</script>

<section class="page">
  <PageHeader title="Not found" />
  <EmptyState icon="search" title="Page not found" body="This route does not exist in Muse yet.">
    <a class="button" href="/">Back to Home</a>
  </EmptyState>
</section>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
  }

  .button {
    display: inline-flex;
    align-items: center;
    height: 36px;
    padding: 0 var(--space-5);
    border-radius: 18px;
    background: var(--color-accent);
    color: var(--color-accent-ink);
    font-size: 13px;
    font-weight: 600;
  }
</style>
