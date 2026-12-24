<script lang="ts">
  import type { Part } from "./document";
  import { freeName, groupsOf } from "./parts";

  type Props = {
    /** Every part of the project. */
    all: Part[];
    parts: Part[];
    /** Undefined makes a new group, null takes the parts out of theirs. */
    regroup: (group?: string | null) => void;
  };
  let { all, parts, regroup }: Props = $props();

  const NEW = "\n";
  const groups = $derived(groupsOf(all));
  const shared = $derived(parts.every((p) => p.group === parts[0].group) ? (parts[0].group ?? "") : null);
  /** The name of the group, if these parts are exactly all of it. */
  const whole = $derived(
    shared && all.filter((p) => p.group === shared).length === parts.length && parts.length > 1 ? shared : null,
  );

  function choose(value: string) {
    regroup(value === NEW ? undefined : value || null);
  }

  function rename(input: HTMLInputElement) {
    const wanted = input.value.trim();
    const others = groups.filter((g) => g !== whole).map((name) => ({ name }));
    if (wanted && wanted !== whole) regroup(freeName(wanted, others));
    else input.value = whole!;
  }
</script>

<label for="group-of" title="Parts of a group are selected and moved together (Ctrl+G, Ctrl+Shift+G to take out)">
  Group
</label>
<select id="group-of" value={shared} onchange={(event) => choose(event.currentTarget.value)}>
  <option value="">None</option>
  {#each groups as g (g)}
    <option value={g}>{g}</option>
  {/each}
  <option value={NEW}>New group</option>
</select>
{#if whole}
  <label for="group-name">Group name</label>
  {#key whole}
    <input id="group-name" type="text" value={whole} onchange={(event) => rename(event.currentTarget)} />
  {/key}
{/if}

<style>
  label {
    margin-top: 10px;
    color: var(--muted);
  }

  select,
  input {
    width: 100%;
  }
</style>
