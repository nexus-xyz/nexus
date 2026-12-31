import type { Rect } from './web'

// Video: a Remotion film of the session's folder, played beside the chat. Main owns the film's page (src/main/film) and
// a process that builds it (src/film/worker). A window says where to show it, and draws everything around it. The clock
// does not come this way: it has a port of its own (src/shared/film/messages.ts).
//
// Frames are whole numbers from 0. A range is half open: `from` is in it, `to` is not. Areas are parts of the picture, 0 to 1.

/** One film of a project, as the project registers it. */
export interface FilmComposition {
  /** Its id in the project. */
  id: string
  width: number
  height: number
  fps: number
  /** How many frames it has. */
  duration: number
}
/** A folder with films in it, inside the session's folder. */
export interface FilmProject {
  /** Its path from the session's folder. Empty: the session's folder itself. */
  path: string
  name: string
  /** When its manifest was made, in milliseconds since 1970. The newest project comes first in the picker. */
  made?: number
  /** Its films, when they were last seen. Nobody runs a project only to list them. */
  films?: string[]
}

export interface FilmScene {
  id: string
  name: string
  from: number
  to: number
  /** Its track in the film: a higher one is nearer to the viewer. Absent: later in the list is nearer. */
  layer?: number
}
export interface FilmSound {
  id: string
  name: string
  track: 'music' | 'effects' | 'voice'
  from: number
  to: number
  /** Null: it changes while it plays, or nobody knows. */
  volume: number | null
}
/** `file`: the film file says so, and it is whole. `seen`: what played so far, so there may be more. */
export interface FilmTimeline {
  source: 'file' | 'seen'
  scenes: FilmScene[]
  sounds: FilmSound[]
}

/** Where something is written. */
export interface FilmSource {
  /** From the project's folder. */
  file: string
  line: number
  column: number
  component: string | null
}
export interface FilmProblem {
  kind: 'build' | 'run'
  text: string
  at: FilmSource | null
}

/**
 * Why there is nothing to play. `cloud`: the session is not on this computer. `ask`: nobody said yet that this project's
 * code may run. `missing`: `needs` names the packages that are not installed.
 */
export type FilmNone =
  | { why: 'cloud' | 'untrusted' | 'no-project' | 'no-film' | 'ask' }
  | { why: 'missing'; needs: string[] }
  | { why: 'unsupported'; text: string }

export interface FilmExport {
  id: string
  state: 'working' | 'done' | 'failed' | 'cancelled'
  /** 0 to 1. */
  part: number
  /** From the project's folder. */
  file: string
  text: string | null
}
export interface FilmVersion {
  id: string
  /** Milliseconds since 1970. */
  at: number
  /** From 1, by film. */
  number: number
  composition: string
  /** What a version can still do. `play`: its files changed in a way that nobody can put back. */
  can: 'restore' | 'play' | 'nothing'
  /** Files saved before a restore, without a build to play. */
  filesOnly?: boolean
  /** On the newest one: the last restore of this film can be undone. */
  canUndo?: boolean
}

export interface FilmState {
  session: string
  /** Null: there is a film. */
  none: FilmNone | null
  projects: FilmProject[]
  project: string | null
  compositions: FilmComposition[]
  /** The one that is open. */
  open: FilmComposition | null
  /** What is on screen: a new one with each build that worked. Null until the first. */
  revision: string | null
  building: boolean
  /** The last good picture stays on screen. */
  problem: FilmProblem | null
  timeline: FilmTimeline | null
  versions: FilmVersion[]
  /** The version on screen in place of the film as it is now. */
  showing: string | null
  exporting: FilmExport | null
  /** An export or a restore that this computer cannot do, and why. */
  noExport: string | null
  /** Something the person has to know once, such as files that a stopped restore left alone. */
  notice?: string | null
  /** Another project waits for the person's yes, and the rest here is still the film that was open. */
  asking?: { project: string; composition: string | null } | null
}

export interface FilmPicture {
  frame: number
  /** A `data:` address. Null: it could not be drawn in time. Never an older picture instead. */
  url: string | null
}
/** A file that a restore changes. */
export interface FilmChange {
  path: string
  how: 'write' | 'delete' | 'add'
  /** Somebody changed it after the last version. */
  outside: boolean
}

export interface FilmApi {
  /** Pushes `app.film.changed` for this session to the window from now on. Opens nothing that runs code before a yes. */
  'app.film.watch': { params: { session: string; on: boolean }; result: FilmState | null }
  /** The person lets this project's code run on this computer. Only they can: no agent and no film asks this. */
  'app.film.allow': { params: { session: string; project: string }; result: void }
  /** With no project and no film it stays with the open one, and drops what `asking` waits for. */
  'app.film.choose': { params: { session: string; project?: string; composition?: string }; result: void }
  /** Looks for projects again. The list comes with `app.film.changed`. */
  'app.film.look': { params: { session: string }; result: void }
  /** Builds again from nothing, also after a crash. */
  'app.film.reload': { params: { session: string }; result: void }
  /** As `app.web.place`. */
  'app.film.place': { params: { session: string; rect: Rect | null; view?: { width: number; height: number }; fills?: boolean }; result: void }
  /** What is on screen now, to show while something of the app lies over it. */
  'app.film.still': { params: { session: string }; result: string | null }
  /** A port to the film's clock comes to this window. False: there is no film. */
  'app.film.connect': { params: { session: string }; result: boolean }
  /** Small pictures for the timeline. Newer asks go first. */
  'app.film.pictures': { params: { session: string; revision: string; frames: number[]; width: number }; result: FilmPicture[] }
  /** Loudness of a sound, 0 to 1, from its start to its end. Null: it cannot be read. */
  'app.film.wave': { params: { session: string; revision: string; sound: string; points: number }; result: number[] | null }
  /** Keeps a picture for a note. It stays on this computer, out of the project, until the note is sent. Null: no picture. */
  'app.film.keepPicture': { params: { session: string; note: string; revision: string; frame: number; area: Rect | null }; result: string | null }
  /** Puts the pictures of notes that go now where an agent can read them. The paths, in the same order. */
  'app.film.sharePictures': { params: { session: string; notes: string[] }; result: (string | null)[] }
  'app.film.dropPictures': { params: { session: string; notes: string[] }; result: void }
  /** A turn ended: what the film is now becomes a version, if it changed. */
  'app.film.keepVersion': { params: { session: string }; result: void }
  /** Null: back to the film as it is now. */
  'app.film.showVersion': { params: { session: string; version: string | null }; result: void }
  'app.film.changes': { params: { session: string; version: string }; result: FilmChange[] }
  /** `seen`: the paths the person read in `changes`. It does nothing when there are others by now. */
  'app.film.restore': { params: { session: string; version: string; seen: string[] }; result: { done: boolean; text: string | null } }
  'app.film.undoRestore': { params: { session: string }; result: { done: boolean; text: string | null } }
  'app.film.export': { params: { session: string }; result: void }
  'app.film.cancelExport': { params: { session: string; id: string }; result: void }
}
export interface FilmEvents {
  'app.film.changed': FilmState
  /** An agent opens Video. */
  'app.film.wants': { session: string }
}
