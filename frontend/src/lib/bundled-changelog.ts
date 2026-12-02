import { VERSION } from './version'

export type ChangelogEntry = {
	version: string
	title: string | null
	/** YYYY-MM-DD */
	date: string | null
	/** Markdown, in the subset `release-notes.ts` parses. */
	notes: string
}

// Replaced at build time by vite.config.ts with every `changelog/<version>.md`.
declare const __BUNDLED_CHANGELOG__: ChangelogEntry[] | undefined

/** Every release's notes, newest first; empty outside a Vite build. */
export const BUNDLED_CHANGELOG: ChangelogEntry[] =
	typeof __BUNDLED_CHANGELOG__ === 'undefined' ? [] : __BUNDLED_CHANGELOG__

/** This version's notes, or null when the build had none. */
export const BUNDLED_RELEASE_NOTES: string | null =
	BUNDLED_CHANGELOG.find((entry) => entry.version === VERSION)?.notes ?? null
