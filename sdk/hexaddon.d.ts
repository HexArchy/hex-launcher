// Types of the Hex Launcher add-on API, version 2 (docs/addons.md). Put this file next to your script: editors pick it up through
// jsconfig.json and complete every name below. It is never packed into the add-on.

/** The only global an add-on has. */
declare const hex: HexApi;

interface HexApi {
  /** The API version your manifest asked for (`apiVersion`). It never changes under a running add-on. */
  readonly apiVersion: 1 | 2;

  /** Answer a question of Hex. One handler per name; a second one replaces the first. */
  on<K extends keyof HexHandlers>(name: K, handler: (request: HexHandlers[K]['request']) => HexHandlers[K]['answer'] | Promise<HexHandlers[K]['answer']>): void;

  /** Things that happen in Hex. Declare each name in `contributes.events`. (API 2) */
  readonly events: {
    /** Any number of listeners per event. Returns a function that stops listening. */
    on<K extends keyof HexEvents>(name: K, listener: (data: HexEvents[K]) => void | Promise<void>): () => void;
  };

  info(): Promise<{ apiVersion: number; hostApiVersion: number; version: string }>;

  /** Lines for you, shown in Settings > Add-ons > For developers > Log. `console.log` and friends go there too. (API 2) */
  readonly log: Record<'debug' | 'info' | 'warn' | 'error', (...values: unknown[]) => void>;

  /** Ask Hex to request your rows, games and stores again, for example after your data changed. At most once per 10 s. (API 2) */
  refresh(): Promise<true>;

  readonly permissions: {
    /** What the user has granted so far. (API 2) */
    list(): Promise<HexPermission[]>;
    has(name: HexPermission): Promise<boolean>;
  };

  /** Values of `contributes.settings`, defaults filled in. */
  readonly settings: { get<T = Record<string, string | number | boolean>>(): Promise<T> };

  readonly i18n: {
    /** A text from your language files (`contributes.locales`) in the language of Hex. */
    t(key: string, vars?: Record<string, string | number | boolean>): Promise<string>;
    readonly lang: string;
  };

  /** Your own small store. Needs `storage`. 128 keys, 32 KB per value, 256 KB in total. */
  readonly storage: {
    get<T = unknown>(key: string): Promise<T | null>;
    /** `fallback` is returned when nothing is stored. (API 2) */
    get<T>(key: string, fallback: T): Promise<T>;
    set(key: string, value: HexJson): Promise<true>;
    /** True when the key existed. */
    remove(key: string): Promise<boolean>;
    keys(): Promise<string[]>;
  };

  /** One quiet line at the bottom of the window. Needs `notifications`. */
  toast(text: string): Promise<true>;
  notify(title: string, body?: string): Promise<true>;

  /** The user's library. Needs `games.read`. */
  readonly games: {
    list(): Promise<HexGame[]>;
    /** One game, or null. (API 2) */
    get(id: string): Promise<HexGame | null>;
  };

  readonly net: {
    /** https only, only hosts you declared as `net:<host>`. */
    fetch(url: string, options?: HexFetchOptions): Promise<HexResponse>;
  };
}

/** Every call that fails rejects with this. */
interface HexError extends Error {
  code: HexErrorCode;
  /** The method that failed, for example `storage.set`. (API 2) */
  method: string;
}

type HexErrorCode =
  /** The permission is not declared, or the user has not granted it. The message says which. */
  | 'denied'
  /** The add-on is switched off. */
  | 'disabled'
  | 'unknown_method'
  | 'bad_params'
  /** Too many calls. Wait and try again. */
  | 'rate_limited'
  /** The add-on's storage is full. */
  | 'quota'
  /** The url is not covered by a granted `net:` permission. */
  | 'net_denied'
  | 'not_found'
  | 'failed';

type HexJson = null | boolean | number | string | HexJson[] | { [key: string]: HexJson };
/** A plain text, or one per language. */
type HexText = string | { en?: string; ru?: string; [lang: string]: string | undefined };
/** An image of your package (`img/a.png`), or a `data:image/png|jpeg|webp|gif;base64,` url up to 150 KB. */
type HexImage = string;

type HexPermission =
  | 'storage' | 'notifications' | 'games.read' | 'games.activity' | 'home.sections' | 'game.actions' | 'game.panels' | 'library.source'
  | 'theme' | 'wallpapers' | 'store.data' | 'metadata' | 'launch.hooks' | 'commands' | 'background' | 'launch.exe' | 'store.provider'
  | 'events.library' | 'events.games' | 'events.downloads' | `net:${string}` | `override:${string}`;

interface HexGame {
  id: string;
  title: string;
  /** `steam`, `epic`, `gog` ... */
  source: string;
  installed: boolean;
  /** Unix time in seconds. Only with `games.activity`. (API 2) */
  lastPlayed?: number | null;
  /** Only with `games.activity`. (API 2) */
  playtimeSeconds?: number;
  /** Only with `games.activity`. (API 2) */
  favorite?: boolean;
}

/** The game an action, panel or hook is about. Without `games.read` only `id` is there. */
type HexGameRef = { id: string } & Partial<Pick<HexGame, 'title' | 'source' | 'installed'>>;

interface HexFetchOptions {
  method?: 'GET' | 'POST';
  /** Accept, Accept-Language, Content-Type, Authorization, X-Api-Key, If-None-Match. */
  headers?: Record<string, string>;
  /** Up to 16 KB, POST only. */
  body?: string;
}

interface HexResponse {
  status: number;
  ok: boolean;
  text: string;
  /** The answer was longer than 512 KB and was cut. */
  truncated: boolean;
  json<T = unknown>(): T;
}

/** What Hex may open for you: a web page, a store link, or (with `launch.exe`) a program in a folder the user picked. */
type HexLaunch = { url: string } | { exe: string; args?: string[] };
/** What an action may answer. Nothing at all is fine too. */
type HexAction = void | null | { toast?: string; launch?: HexLaunch };
type HexActionOrPlay = HexAction | { play: string };

type HexList<T> = T[] | { items: T[] };

interface HexTile {
  id: string;
  title: string;
  subtitle?: string;
  art?: HexImage;
  launch?: HexLaunch;
  /** Id of a library game: Hex shows that game with its own art. Needs `games.read`. */
  game?: string;
}

interface HexArt { cover?: HexImage; square?: HexImage; hero?: HexImage; logo?: HexImage; icon?: HexImage }

interface HexStoreGame {
  id: string;
  title: string;
  subtitle?: string;
  installed?: boolean;
  /** Counts only for an installed game. */
  updateAvailable?: boolean;
  version?: string;
  sizeBytes?: number;
  art?: HexImage | HexArt;
}

type HexDownloadState = 'queued' | 'preparing' | 'downloading' | 'paused' | 'verifying' | 'installing' | 'done' | 'failed';
type HexDownloadKind = 'install' | 'update' | 'move';
/** Reasons Hex has its own words for. */
type HexDownloadIssue =
  | 'clientMissing' | 'clientDidNotClose' | 'unknownFormat' | 'noSpace' | 'folderTaken' | 'writeFailed' | 'moveFailed' | 'interrupted' | 'storeError' | 'startFailed';

interface HexStoreDownload {
  /** Id of your game. */
  game: string;
  title?: string;
  /** `install` when left out. */
  kind?: HexDownloadKind;
  state: HexDownloadState;
  bytesDone?: number;
  bytesTotal?: number;
  /** Bytes per second. Hex works out the time left. */
  speedBps?: number;
  /** Why it failed. */
  issue?: HexDownloadIssue;
  /** Why it failed, in your own words for the user. */
  error?: string;
}

/** The drive the user chose in Hex (`D:`): its name and free space, nothing about what is on it. */
interface HexTarget { drive: string; freeBytes: number | null }

type HexStoreRequest = { store: string; game: string; lang: string };

type HexNode =
  | { type: 'stack'; children: HexNode[] }
  | { type: 'heading'; text: string }
  | { type: 'text'; text: string; tone?: 'good' | 'warn' | 'bad' }
  | { type: 'row'; label: string; value: string }
  | { type: 'badge'; text: string; tone?: 'good' | 'warn' | 'bad' }
  | { type: 'progress'; value: number; label?: string }
  | { type: 'image'; src: HexImage; alt?: string }
  | { type: 'button'; id: string; label: string }
  | { type: 'divider' };

interface HexHandlers {
  'home.section': { request: { section: string; lang: string }; answer: HexList<HexTile> };
  'tile.activate': { request: { section: string; item: string }; answer: HexActionOrPlay };
  'game.action': { request: { action: string; game: HexGameRef }; answer: HexActionOrPlay };
  'game.panel': { request: { panel: string; game: HexGameRef; action?: string; lang: string }; answer: { ui: HexNode } };
  'library.games': { request: { source: string; lang: string }; answer: HexList<HexTile & { launch: HexLaunch }> };
  'store.data': {
    request: { source: string; lang: string };
    answer: HexList<{ id: string; title: string; url?: string; art?: HexImage; currency?: string; price?: number; regular?: number }>;
  };
  'metadata.get': {
    request: { provider: string; game: HexGameRef; lang: string };
    answer: { description?: string; developer?: string; publisher?: string; release?: string; genres?: string[]; art?: HexArt };
  };
  'command.run': { request: { command: string; lang: string }; answer: HexAction };
  'task.run': { request: { task: string; lang: string }; answer: void };
  'launch.before': { request: { hook: string; game: HexGameRef; lang: string }; answer: void | { toast?: string } };
  'launch.after': { request: { hook: string; game: HexGameRef; lang: string }; answer: void | { toast?: string } };

  // A store of your own: `contributes.stores` (API 2). Implement the handlers of the capabilities you declared.
  'store.library': { request: { store: string; lang: string }; answer: HexList<HexStoreGame> };
  'store.launch': { request: HexStoreRequest; answer: HexAction };
  /** Start the install and answer at once; report how it goes from `store.downloads`. `target` comes with `driveChoice`. */
  'store.install': { request: HexStoreRequest & { target?: HexTarget }; answer: HexAction };
  'store.update': { request: HexStoreRequest; answer: HexAction };
  'store.uninstall': { request: HexStoreRequest; answer: HexAction };
  'store.pause': { request: HexStoreRequest; answer: HexAction };
  'store.resume': { request: HexStoreRequest; answer: HexAction };
  'store.cancel': { request: HexStoreRequest; answer: HexAction };
  'store.move': { request: HexStoreRequest & { target: HexTarget }; answer: HexAction };
  /** Asked about once a second while something is active. */
  'store.downloads': { request: { store: string; lang: string }; answer: HexList<HexStoreDownload> };

  // Replacing a built-in integration: `overrides`.
  'provider.library': { request: { provider: string; lang: string }; answer: HexList<{ id: string; title: string; installed?: boolean; subtitle?: string; art?: HexImage | HexArt; launch?: HexLaunch }> };
  'provider.launch': { request: { provider: string; game: string; lang: string }; answer: { launch: HexLaunch } };
  'provider.art': { request: { provider: string; game: { id: string; title: string }; lang: string }; answer: HexArt };
  'provider.storeData': { request: { provider: string; query: string; lang: string }; answer: HexList<{ id: string; title: string; url?: string; art?: HexImage; currency?: string; price?: number; regular?: number }> };
}

interface HexEvents {
  /** Needs `events.library`. `added` and `removed` (ids) come only with `games.read`. */
  'library.changed': { total: number; installed: number; added?: string[]; removed?: string[] };
  /** Needs `events.games`. */
  'game.started': { game: HexGameRef };
  'game.stopped': { game: HexGameRef; seconds: number };
  /** Needs `events.downloads`. On every change of state, and at most every 2 s while bytes arrive. */
  'download.changed': {
    /** Id of the library game. */
    id: string;
    /** `steam`, `epic` ..., `custom` for a store of an add-on. */
    source: string | null;
    /** Only with `games.read`. */
    title?: string | null;
    kind: HexDownloadKind;
    state: HexDownloadState;
    issue: HexDownloadIssue | null;
    error: string | null;
    bytesDone: number | null;
    bytesTotal: number | null;
    speedBps: number | null;
    etaSecs: number | null;
  };
}
