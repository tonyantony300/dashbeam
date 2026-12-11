// Types for vite.config.ts, which imports the plain-JS changelog reader.
export type ChangelogEntry = {
	version: string
	title: string | null
	/** YYYY-MM-DD */
	date: string | null
	notes: string
}

export function loadChangelog(dir?: string): ChangelogEntry[]
