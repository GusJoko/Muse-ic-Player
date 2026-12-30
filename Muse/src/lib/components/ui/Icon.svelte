<script lang="ts">
  import { iconPaths, type IconName } from "./icons";

  interface Props {
    name: IconName;
    size?: number;
    /** Filled icons (play/pause) ignore stroke width. */
    strokeWidth?: number;
  }

  let { name, size = 20, strokeWidth = 1.7 }: Props = $props();
</script>

<svg
  viewBox="0 0 24 24"
  width={size}
  height={size}
  fill="none"
  stroke="currentColor"
  stroke-width={strokeWidth}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  focusable="false"
>
  {@html iconPaths[name]}
</svg>
