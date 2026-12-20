// The embedded YouTube player, driven through the iframe API's postMessage protocol (no
// script to load): `seek()` commands, and the current time from its `infoDelivery`
// messages (sent after we say we're `listening`), interpolated between messages.

import type { BarTiming } from './api'

export class YouTubePlayer {
  /** Seconds, updated ~10 times a second while playing. */
  time = $state(0)
  playing = $state(false)

  #iframe: HTMLIFrameElement | null = null
  #reported = { time: 0, at: 0, rate: 1 }
  #heard = false

  /** Svelte attachment for the player's iframe (`{@attach player.attach}`). */
  attach = (iframe: HTMLIFrameElement) => {
    this.#iframe = iframe
    this.#heard = false
    const listen = () => {
      if (!this.#heard) this.#post({ event: 'listening', id: 1, channel: 'widget' })
    }
    const onMessage = (e: MessageEvent) => {
      if (e.source !== iframe.contentWindow || typeof e.data !== 'string') return
      let msg: { event?: string; info?: { currentTime?: number; playerState?: number; playbackRate?: number } }
      try {
        msg = JSON.parse(e.data)
      } catch {
        return
      }
      this.#heard = true
      const info = msg.info
      if (!info) return
      if (typeof info.playbackRate === 'number') this.#reported.rate = info.playbackRate
      if (typeof info.playerState === 'number') {
        this.#reported = { ...this.#reported, time: this.#now(), at: performance.now() }
        this.playing = info.playerState === 1
      }
      if (typeof info.currentTime === 'number') {
        this.#reported = { ...this.#reported, time: info.currentTime, at: performance.now() }
        this.time = info.currentTime
      }
    }
    window.addEventListener('message', onMessage)
    iframe.addEventListener('load', listen)
    // the player may not be ready at `load`: keep asking until it answers
    const retry = setInterval(listen, 1000)
    const tick = setInterval(() => {
      if (this.playing) this.time = this.#now()
    }, 100)
    return () => {
      window.removeEventListener('message', onMessage)
      iframe.removeEventListener('load', listen)
      clearInterval(retry)
      clearInterval(tick)
      if (this.#iframe === iframe) this.#iframe = null
    }
  }

  #now() {
    const r = this.#reported
    return this.playing ? r.time + ((performance.now() - r.at) / 1000) * r.rate : r.time
  }

  #post(msg: unknown) {
    this.#iframe?.contentWindow?.postMessage(JSON.stringify(msg), '*')
  }

  #command(func: string, args: unknown[] = []) {
    this.#post({ event: 'command', func, args, id: 1, channel: 'widget' })
  }

  /** Play from `t` seconds. */
  seek(t: number) {
    this.#command('seekTo', [t, true])
    this.#command('playVideo')
    this.time = t
    this.#reported = { ...this.#reported, time: t, at: performance.now() }
  }
}

export const embedUrl = (id: string) =>
  `https://www.youtube-nocookie.com/embed/${id}?enablejsapi=1&rel=0&modestbranding=1&origin=${encodeURIComponent(location.origin)}`

/** The bar being played at `t` (the latest playing that contains it), if any. */
export function barAt(timings: BarTiming[], t: number): number | null {
  let bar: number | null = null
  for (const b of timings) {
    if (b.start > t) break
    if (t < b.end) bar = b.bar
  }
  return bar
}

/** When a bar is first played, if known. */
export const barStart = (timings: BarTiming[], bar: number): number | null =>
  timings.find((b) => b.bar === bar)?.start ?? null
