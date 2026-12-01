<script lang="ts">
  let {
    size = 16,
    strokeWidth = 2,
    class: className = "",
    style = "",
  }: {
    size?: number;
    strokeWidth?: number;
    class?: string;
    style?: string;
  } = $props();
</script>

<!-- Minimalist Lucide-style stroke icon: one hand holding a phone with a blank screen -->
<svg
  xmlns="http://www.w3.org/2000/svg"
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width={strokeWidth}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  class={className}
  {style}
>
  <!-- Blank-screen smartphone outline -->
  <rect x="7.5" y="2" width="10" height="15.5" rx="2" />
  <!-- Thumb resting on left bezel & palm curving down to wrist -->
  <path d="M7.5 9.6C6.6 8.6 5.2 8.9 4.7 10.2L4.3 14.8C4.2 18.1 6.2 20.6 9 22" />
  <!-- Curled fingers gripping right bezel & lower palm curving to wrist -->
  <path d="M17.5 6.6H18.8A1.45 1.45 0 0 1 18.8 9.5H17.5" />
  <path d="M18.8 9.5A1.45 1.45 0 0 1 18.8 12.4H17.5" />
  <path d="M18.8 12.4C20.4 12.4 20.5 14.4 20.1 16C19.6 18.5 18 20.6 15.6 22" />
</svg>
