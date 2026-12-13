<script lang="ts">
  let {
    message,
  }: {
    message: string;
  } = $props();
</script>

<div class="card-empty flex min-h-[340px] w-full items-center justify-center px-6 py-12 text-center">
  <p class="text-[15px] font-bold" style="color: var(--text);">
    {message}
  </p>
</div>
