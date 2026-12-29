<script lang="ts">
  import { goto } from "$app/navigation";
  import { page } from "$app/state";

  $effect(() => {
    const id = page.params.id;
    if (id) {
      void goto(`/streaming/collection/${encodeURIComponent(id)}`, { replaceState: true });
    }
  });
</script>
