<script lang="ts">
  // The video's YouTube description and top comments. Links open YouTube's targets in a
  // new tab, timestamps seek the player. Untrusted text: rendered as text only.
  import { ChevronDown, Heart, MessageSquare, Pin, ThumbsUp } from 'lucide-svelte'
  import { fmtCount, type Comment, type YouTubeData } from './api'
  import type { YouTubePlayer } from './player.svelte'
  import { ago, parts } from './ytext'

  let { youtube, comments = [], duration, player }: { youtube?: YouTubeData | null; comments?: Comment[]; duration: number; player: YouTubePlayer } = $props()

  let more = $state(false) // whole description
  let open = $state(false) // the comments
  const description = $derived(youtube?.description.trim() ?? '')
  const long = $derived(description.split('\n').length > 3 || description.length > 280)
</script>

{#snippet rich(text: string)}{#each parts(text, duration || Infinity) as p}{#if p.url}<a href={p.url} target="_blank" rel="noreferrer noopener" class="text-accent underline decoration-accent/30 underline-offset-2 transition-colors duration-150 ease-out hover:decoration-accent">{p.text}</a>{:else if p.seek != null}<button class="font-mono text-accent tabular-nums underline decoration-accent/30 underline-offset-2 transition-colors duration-150 ease-out hover:decoration-accent" title="Play the video from here" onclick={() => player.seek(p.seek!)}>{p.text}</button>{:else}{p.text}{/if}{/each}{/snippet}

<div class="space-y-3">
  {#if description}
    <section class="rounded-xl border border-fg/8 bg-surface p-3">
      <h2 class="text-xs font-medium text-fg-3">Description</h2>
      <p class="mt-1.5 text-sm leading-6 break-words whitespace-pre-wrap text-fg-2 {more || !long ? '' : 'line-clamp-3'}">{@render rich(description)}</p>
      {#if long}
        <button class="mt-1 inline-flex items-center gap-1 text-xs text-fg-3 transition-colors duration-150 ease-out hover:text-fg" aria-expanded={more} onclick={() => (more = !more)}>
          <ChevronDown size={14} class="transition-transform duration-150 ease-out {more ? 'rotate-180' : ''}" />{more ? 'Less' : 'More'}
        </button>
      {/if}
    </section>
  {/if}

  {#if comments.length}
    <section class="rounded-xl border border-fg/8 bg-surface p-3">
      <button class="flex w-full items-center gap-1.5 text-left text-xs font-medium text-fg-3 transition-colors duration-150 ease-out hover:text-fg" aria-expanded={open} onclick={() => (open = !open)}>
        <MessageSquare size={14} /> Top comments<span class="font-mono font-normal tabular-nums">· {youtube?.comments ? fmtCount(youtube.comments) : comments.length}</span>
        <ChevronDown size={14} class="ml-auto transition-transform duration-150 ease-out {open ? 'rotate-180' : ''}" />
      </button>
      {#if open}
        <ul class="mt-2 space-y-3">
          {#each comments as c, i (i)}
            <li class="text-sm">
              <div class="flex flex-wrap items-center gap-x-2 text-xs text-fg-3">
                <span class="font-medium text-fg-2">{c.author || 'Anonymous'}</span>
                {#if c.time}<span>{ago(c.time)}</span>{/if}
                {#if c.pinned}<span class="inline-flex items-center gap-1" title="Pinned by the uploader"><Pin size={12} /> Pinned</span>{/if}
                {#if c.hearted}<span class="inline-flex items-center" title="Hearted by the uploader"><Heart size={12} class="text-negative" fill="currentColor" /></span>{/if}
                {#if c.likes}<span class="ml-auto inline-flex items-center gap-1 font-mono tabular-nums" title="{c.likes.toLocaleString()} likes"><ThumbsUp size={12} />{fmtCount(c.likes)}</span>{/if}
              </div>
              <p class="mt-0.5 leading-6 break-words whitespace-pre-wrap text-fg">{@render rich(c.text)}</p>
            </li>
          {/each}
        </ul>
      {/if}
    </section>
  {/if}
</div>
