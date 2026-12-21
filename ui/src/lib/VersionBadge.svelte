<script lang="ts">
  import { appVersion, go, upToDate } from './state.svelte'

  /** `full`: the system page's version of it (subject, date, latest commit). */
  let { full = false }: { full?: boolean } = $props()

  const v = $derived(appVersion.info)
  const fresh = $derived(upToDate(v))
  const short = (sha: string) => sha.slice(0, 7)
  const ago = (iso: string) => {
    const s = (Date.now() - new Date(iso).getTime()) / 1000
    if (!isFinite(s)) return ''
    if (s < 90) return 'just now'
    if (s < 5400) return `${Math.round(s / 60)} min ago`
    if (s < 129600) return `${Math.round(s / 3600)} h ago`
    return `${Math.round(s / 86400)} d ago`
  }
  const status = $derived.by(() => {
    const d = v?.deploy
    if (!v?.commit || !d || fresh === null) return null
    if (fresh) return { tone: 'positive', text: 'up to date' }
    const behind = d.behind ? `${d.behind} commit${d.behind > 1 ? 's' : ''} behind` : 'out of date'
    const doing = { building: ', building the update', deploying: ', deploying the update', failed: ', update failed', idle: '' }[d.state]
    return { tone: d.state === 'failed' ? 'negative' : 'warning', text: behind + doing }
  })
</script>

{#if v?.commit}
  {#if full}
    <div class="flex flex-col gap-1 text-sm">
      <div class="flex flex-wrap items-baseline gap-x-2">
        <span class="font-mono text-fg tabular-nums">{short(v.commit.sha)}</span>
        <span class="text-fg">{v.commit.subject}</span>
        <span class="text-fg-3">{ago(v.commit.date)}{v.dirty ? ', with local changes' : ''}</span>
      </div>
      {#if status && v.deploy}
        <div class="flex flex-wrap items-baseline gap-x-2">
          <span class="flex items-center gap-1.5"><span class="size-1.5 rounded-full {status.tone === 'positive' ? 'bg-positive' : status.tone === 'negative' ? 'bg-negative' : 'bg-accent'}"></span>{status.text}</span>
          {#if !fresh}
            <span class="text-fg-3">master is at <span class="font-mono tabular-nums">{short(v.deploy.latest.sha)}</span> {v.deploy.latest.subject} ({ago(v.deploy.latest.date)})</span>
          {/if}
          <span class="text-fg-3">· checked {ago(new Date(v.deploy.checked * 1000).toISOString())}</span>
        </div>
      {/if}
    </div>
  {:else}
    <button class="flex min-w-0 items-center gap-1.5 text-xs text-fg-3 hover:text-fg-2" onclick={() => go('#/about')} title={`${v.commit.sha}\n${v.commit.subject}`}>
      {#if status}<span class="size-1.5 shrink-0 rounded-full {status.tone === 'positive' ? 'bg-positive' : status.tone === 'negative' ? 'bg-negative' : 'bg-accent'}"></span>{/if}
      <span class="font-mono tabular-nums">{short(v.commit.sha)}</span>
      <span class="truncate">{v.commit.subject}</span>
      <span class="shrink-0">· {ago(v.commit.date)}{#if status}{` · ${status.text}`}{/if}</span>
    </button>
  {/if}
{/if}
