<script lang="ts">
  import { embedUrl, type YouTubePlayer } from './player.svelte'

  let { id, player }: { id: string; player: YouTubePlayer } = $props()
</script>

<div class="overflow-hidden rounded-2xl border border-white/10 bg-black shadow-2xl shadow-black/50">
  <iframe
    {@attach player.attach}
    title="Video"
    class="aspect-video w-full"
    src={embedUrl(id)}
    allow="autoplay; encrypted-media; picture-in-picture"
    allowfullscreen
  ></iframe>
</div>
