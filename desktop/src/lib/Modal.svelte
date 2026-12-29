<script lang="ts">
  import type { Snippet } from 'svelte';

  let { title, onclose, children }: { title: string; onclose: () => void; children: Snippet } =
    $props();

  function open(dialog: HTMLDialogElement) {
    dialog.showModal();
    return () => dialog.close();
  }
</script>

<dialog {@attach open} oncancel={(e) => (e.preventDefault(), onclose())} aria-label={title}>
  <h2>{title}</h2>
  {@render children()}
</dialog>
