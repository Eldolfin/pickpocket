import { dropSong } from './prefetch'
import { api, type Health, type JobEvent, type Page, type QueuedJob, type Song, type Stage, type Updates, type VersionInfo } from './api'
import { askPermission, notifyFinished } from './notify'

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

// ---------------------------------------------------------------- running version (footer, #/about)

export const appVersion = $state({ info: null as VersionInfo | null })
export async function refreshVersion() {
  try {
    appVersion.info = await api.appVersion()
  } catch {}
}
/** Whether the running build is master's latest commit (null: unknown). */
export function upToDate(v: VersionInfo | null): boolean | null {
  if (!v?.commit || !v.deploy) return null
  return v.deploy.latest.sha === v.commit.sha
}

// ---------------------------------------------------------------- the followed job (the running one)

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

const finished = (stage: JobState['stage']) => stage === 'done' || stage === 'error'

// ---------------------------------------------------------------- the queue

export const queue = $state({ jobs: [] as QueuedJob[], adding: false, error: null as string | null, updates: null as Updates | null })

/** Reload the queue and follow the running job, unless the followed one is still going. */
export async function refreshQueue() {
  const before = queue.jobs
  queue.jobs = await api.jobs()
  api.updates().then((u) => (queue.updates = u), () => {})
  // automatic updates run in the background: no notifications, not followed
  const asked = (jobs: QueuedJob[]) => jobs.filter((j) => !j.update)
  notifyFinished(asked(before), asked(queue.jobs), (song) => go(`#/song/${song}`))
  // a job finished that we weren't following: its song changed
  const ended = queue.jobs.filter((j) => j.status !== 'queued' && j.status !== 'running' && before.find((b) => b.job === j.job)?.status === 'running')
  for (const j of ended) dropSong(j.song)
  if (ended.length) refreshLibrary()
  const running = queue.jobs.find((j) => j.status === 'running' && !j.update)
  if (running && running.job !== job.id && (!job.id || finished(job.stage) || !queue.jobs.some((j) => j.job === job.id)))
    follow(running)
}

export const isVideo = (u: string) => /(youtube\.com\/(watch\?(.*&)?v=|shorts\/|embed\/)|youtu\.be\/)[\w-]{11}/.test(u) || /^[\w-]{11}$/.test(u)
export const isPlaylist = (u: string) => /youtube\.com\/.*[?&]list=[\w-]+/.test(u)

/** Queue videos and playlists (several URLs at once). A single song already done is opened. */
export async function submit(urls: string[], { force = false, playlist = false } = {}) {
  askPermission()
  queue.adding = true
  queue.error = null
  try {
    const res = await api.start(urls, force, playlist)
    const [first] = res.jobs
    if (res.jobs.length === 1 && !first.job) {
      go(`#/song/${first.song}`)
      return true
    }
    await refreshQueue()
    return true
  } catch (e) {
    queue.error = (e as Error).message
    return false
  } finally {
    queue.adding = false
  }
}

export const startJob = (url: string, force = false) => submit([url], { force })

/** Turn the automatic updates of songs made by an older version on or off. */
export async function setUpdates(enabled: boolean) {
  queue.updates = await api.setUpdates(enabled)
  await refreshQueue()
}

export async function removeJob(id: string) {
  await api.removeJob(id)
  if (job.id === id && finished(job.stage)) dismissJob()
  await refreshQueue()
}

export async function clearFinished() {
  await api.clearJobs()
  if (finished(job.stage)) dismissJob()
  await refreshQueue()
}

// ---------------------------------------------------------------- following one job's events

let unfollow: (() => void) | null = null

export function follow(q: QueuedJob) {
  unfollow?.()
  Object.assign(job, blank(), { id: q.job, song: q.song, url: q.url, stage: 'download' })
  const id = q.job
  unfollow = api.events(
    id,
    (e: JobEvent) => {
      if (job.id !== id) return
      if (e.stage === 'done') {
        job.stage = 'done'
        if (job.song) dropSong(job.song)
        refreshLibrary()
        refreshQueue()
        return
      }
      if (e.stage === 'cancelled') {
        job.stage = 'error'
        job.error = 'Cancelled'
        job.eta = null
        return
      }
      if (e.stage === 'error') {
        job.stage = 'error'
        job.error = e.error
        job.hint = e.hint ?? null
        job.details = e.details ?? null
        job.eta = null
        refreshLibrary()
        refreshQueue()
        return
      }
      if (e.stage === 'download' && e.progress === 0) {
        // replayed from the start: reset per-job collections
        job.pages = []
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

export function dismissJob() {
  unfollow?.()
  unfollow = null
  const id = job.id
  Object.assign(job, blank())
  // forget it on the server too, so it leaves the queue list
  if (id && queue.jobs.some((j) => j.job === id && (j.status === 'done' || j.status === 'error')))
    api.removeJob(id).then(refreshQueue, () => {})
}
