import { api, type Health, type JobEvent, type Page, type Song, type Stage } from './api'

// ---------------------------------------------------------------- routing (#/, #/song/<id>[/<tab>[/<page>]], #/about)

function parse(hash: string) {
  if (hash.startsWith('#/about')) return { name: 'about' as const }
  const m = hash.match(/^#\/song\/([\w-]+)(?:\/(\w+)(?:\/(\d+))?)?/)
  return m
    ? { name: 'song' as const, id: m[1], tab: m[2] ?? 'sheet', page: m[3] != null ? Number(m[3]) : null }
    : { name: 'home' as const }
}

export const route = $state({ current: parse(location.hash) })
window.addEventListener('hashchange', () => (route.current = parse(location.hash)))
export const go = (hash: string) => (location.hash = hash)

// ---------------------------------------------------------------- library

export const library = $state({ songs: [] as Song[], loaded: false })
export async function refreshLibrary() {
  library.songs = await api.songs()
  library.loaded = true
}

/** Set a song's favorite flag and tags (saved in its meta.json); returns what was stored. */
export async function setLibrary(id: string, lib: { favorite: boolean; tags: string[] }) {
  const saved = await api.saveLibrary(id, lib)
  const s = library.songs.find((s) => s.id === id)
  if (s) Object.assign(s, saved)
  return saved
}

/** Every tag used in the library, most used first. */
export function allTags(songs: Song[]) {
  const count = new Map<string, number>()
  for (const s of songs) for (const t of s.tags ?? []) count.set(t, (count.get(t) ?? 0) + 1)
  return [...count.keys()].sort((a, b) => count.get(b)! - count.get(a)! || a.localeCompare(b))
}

// ---------------------------------------------------------------- dependencies (#/about)

export const system = $state({ health: null as Health | null, loading: false, error: null as string | null })
export async function refreshHealth() {
  system.loading = true
  try {
    system.health = await api.health()
    system.error = null
  } catch (e) {
    system.error = (e as Error).message
  } finally {
    system.loading = false
  }
}

// ---------------------------------------------------------------- the running job (one at a time)

export const STAGES: { key: Stage; label: string; hint: string }[] = [
  { key: 'download', label: 'Download', hint: 'Fetching the video from YouTube' },
  { key: 'pages', label: 'Find tab pages', hint: 'Watching the video for each new screen of tab' },
  { key: 'ocr', label: 'Read the tab', hint: 'Reading frets, strings, bars, chords and repeats' },
  { key: 'pdf', label: 'Engrave', hint: 'Typesetting the sheet with Typst' },
]

type JobState = {
  id: string | null
  song: string | null
  url: string
  meta: Song | null
  stage: Stage | 'done' | 'error' | null
  progress: Record<Stage, number>
  /** Seconds left in the current stage, as estimated when `etaAt` (ms) was received. */
  eta: number | null
  etaAt: number
  pages: Page[]
  warnings: string[]
  bars: number | null
  error: string | null
  hint: string | null
  details: string | null
}

const blank = (): JobState => ({
  id: null,
  song: null,
  url: '',
  meta: null,
  stage: null,
  progress: { download: 0, pages: 0, ocr: 0, pdf: 0 },
  eta: null,
  etaAt: 0,
  pages: [],
  warnings: [],
  bars: null,
  error: null,
  hint: null,
  details: null,
})

export const job = $state<JobState>(blank())

export async function startJob(url: string, force = false) {
  Object.assign(job, blank(), { url })
  job.stage = 'download'
  try {
    const res = await api.start(url, force)
    job.song = res.song
    if (!res.job) {
      // already done before: just open it
      Object.assign(job, blank())
      go(`#/song/${res.song}`)
      return
    }
    job.id = res.job
    follow(res.job)
  } catch (e) {
    job.stage = 'error'
    job.error = (e as Error).message
  }
}

/** Attach to a job already running on the server (e.g. started from another tab). */
export async function resumeJob() {
  if (job.id && job.stage !== 'done' && job.stage !== 'error') return
  const [running] = await api.active()
  if (!running || running.job === job.id) return
  Object.assign(job, blank(), { id: running.job, song: running.song, url: running.url, stage: 'download' })
  follow(running.job)
}

function follow(id: string) {
  api.events(
    id,
    (e: JobEvent) => {
      if (e.stage === 'done') {
        job.stage = 'done'
        refreshLibrary()
        return
      }
      if (e.stage === 'download' && e.progress === 0) {
        // replayed from the start: reset per-job collections
        job.pages = []
      }
      if (e.stage === 'error') {
        job.stage = 'error'
        job.error = e.error
        job.hint = e.hint ?? null
        job.details = e.details ?? null
        job.eta = null
        return
      }
      if (e.stage !== job.stage) job.eta = null
      if (e.eta != null) {
        job.eta = e.eta
        job.etaAt = Date.now()
      }
      job.stage = e.stage
      job.progress[e.stage] = Math.max(job.progress[e.stage], e.progress ?? 0)
      for (const s of STAGES) if (STAGES.indexOf(s) < STAGES.findIndex((x) => x.key === e.stage)) job.progress[s.key] = 1
      if (e.meta) job.meta = e.meta
      if (e.page) job.pages.push(e.page)
      if (e.warnings) job.warnings = e.warnings
      if (e.bars != null) job.bars = e.bars
      if (e.error) job.error = e.error
    },
    () => {},
  )
}

export const dismissJob = () => Object.assign(job, blank())
