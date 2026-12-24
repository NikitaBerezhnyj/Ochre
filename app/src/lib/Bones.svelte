<script lang="ts">
  import type { Bone, Command } from "./document";

  type Props = {
    bones: Bone[];
    selected: string | null;
    /** How tall a new skeleton should be. */
    height: number;
    choose: (bone: string) => void;
    change: (commands: Command[]) => void;
  };
  let { bones, selected, height, choose, change }: Props = $props();

  /** Each bone under its parent, with how deep it hangs. */
  const tree = $derived.by(() => {
    const under = (parent: string | null, depth: number): { name: string; depth: number }[] =>
      bones
        .filter((b) => b.parent === parent)
        .flatMap((b) => [{ name: b.name, depth }, ...under(b.name, depth + 1)]);
    return under(null, 0);
  });

  const add = (preset: string) => change([{ type: "add_skeleton", preset, height }]);
</script>

<h2>Bones</h2>
{#if bones.length}
  <ul>
    {#each tree as bone (bone.name)}
      <li>
        <button
          aria-pressed={bone.name === selected}
          title="Select {bone.name}"
          style:padding-left="{10 + bone.depth * 10}px"
          onclick={() => choose(bone.name)}
        >
          {bone.name}
        </button>
      </li>
    {/each}
  </ul>
{:else}
  <p>Bones move the parts attached to them. Add a skeleton as tall as your model:</p>
  <div class="presets">
    <button title="A skeleton for a character on two legs" onclick={() => add("humanoid")}>Two legs</button>
    <button title="A skeleton for an animal on four legs" onclick={() => add("quadruped")}>Four legs</button>
  </div>
{/if}

<style>
  h2 {
    margin: 0 8px 8px;
    font-size: 15px;
    font-weight: 600;
  }

  ul {
    display: grid;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  ul button {
    width: 100%;
    overflow: hidden;
    background: transparent;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  ul button[aria-pressed="true"],
  ul button[aria-pressed="true"]:hover {
    background: var(--high);
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  p {
    margin: 0 8px 10px;
    color: var(--muted);
    line-height: 1.5;
  }

  .presets {
    display: grid;
    gap: 4px;
    margin: 0 8px;
  }
</style>
