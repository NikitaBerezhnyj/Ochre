<script lang="ts">
  import Box from "@lucide/svelte/icons/box";
  import Circle from "@lucide/svelte/icons/circle";
  import Cone from "@lucide/svelte/icons/cone";
  import Cylinder from "@lucide/svelte/icons/cylinder";
  import Pill from "@lucide/svelte/icons/pill";
  import Square from "@lucide/svelte/icons/square";
  import { shapes } from "./parts";

  let { add }: { add: (shape: (typeof shapes)[number]) => void } = $props();

  const icons: Record<string, typeof Box> = { Box, Ball: Circle, Tube: Cylinder, Capsule: Pill, Cone, Plane: Square };
  const items = shapes.map((shape) => ({ shape, Icon: icons[shape.label] }));
</script>

<div class="shapes">
  {#each items as { shape, Icon } (shape.command)}
    <button title={shape.tip} onclick={() => add(shape)}>
      <Icon size={20} strokeWidth={1.75} aria-hidden="true" />
      {shape.label}
    </button>
  {/each}
</div>

<style>
  .shapes {
    display: grid;
    grid-template-columns: repeat(3, 76px);
    gap: 4px;
  }

  button {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    height: 56px;
    padding: 0;
  }
</style>
