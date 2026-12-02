/**
 * `changelog/<version>.md` is the one source of a release's notes: compiled
 * into the app (vite.config.ts) for "What's new" and the Changelog page,
 * copied into latest.json, and placed at the top of the GitHub release body.
 */

import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const __dirname = path.dirname(fileURLToPath(import.meta.url))

export const CHANGELOG_DIR = path.join(__dirname, '../changelog')

export function changelogPath(version, dir = CHANGELOG_DIR) {
	return path.join(dir, `${version}.md`)
}

const HEADER_KEYS = ['title', 'date']

/**
 * Splits a file into its optional header and its notes. `offset` is how many
 * lines precede the notes, so lint problems can point at the real line.
 */
function splitChangelogFile(text) {
	const lines = text.replace(/\r\n?/g, '\n').split('\n')
	const meta = { title: null, date: null }
	const unknownKeys = []
	let start = 0

	const close = lines[0]?.trim() === '---' ? lines.indexOf('---', 1) : -1
	const header = close > 0 ? lines.slice(1, close) : []
	// Only `key: value` lines make a header; anything else is a plain rule.
	if (close > 0 && header.every((line) => /^[\w-]+:/.test(line))) {
		for (const line of header) {
			const key = line.slice(0, line.indexOf(':')).trim()
			const value = line.slice(line.indexOf(':') + 1).trim()
			if (HEADER_KEYS.includes(key)) meta[key] = value || null
			else unknownKeys.push(key)
		}
		start = close + 1
	}

	while (start < lines.length && lines[start].trim() === '') start++
	return {
		...meta,
		notes: lines.slice(start).join('\n').trim(),
		unknownKeys,
		offset: start,
	}
}

/**
 * A changelog file: an optional `---` header with `title:` and `date:`
 * (YYYY-MM-DD), then the notes in Markdown.
 */
export function parseChangelogFile(text) {
	const { offset: _offset, ...parsed } = splitChangelogFile(text)
	return parsed
}

export function formatChangelogFile({ title, date, notes }) {
	const header = [
		'---',
		title ? `title: ${title}` : null,
		date ? `date: ${date}` : null,
		'---',
	].filter(Boolean)
	const body = notes.trim()
	return `${header.join('\n')}\n${body ? `\n${body}\n` : ''}`
}

function readChangelogFile(version, dir) {
	const file = changelogPath(version, dir)
	return fs.existsSync(file) ? fs.readFileSync(file, 'utf8') : null
}

/** The entry's notes (no header), or null when the file is missing or blank. */
export function readChangelogEntry(version, dir = CHANGELOG_DIR) {
	const text = readChangelogFile(version, dir)
	return text === null ? null : parseChangelogFile(text).notes || null
}

const VERSION_FILE = /^(\d+\.\d+\.\d+(?:-[\w.]+)?)\.md$/

/** Newest first; a pre-release sorts just below the release it precedes. */
function compareVersionsDescending(a, b) {
	const [coreA, preA = ''] = a.split('-')
	const [coreB, preB = ''] = b.split('-')
	const partsA = coreA.split('.').map(Number)
	const partsB = coreB.split('.').map(Number)
	for (let i = 0; i < 3; i++) {
		if (partsA[i] !== partsB[i]) return partsB[i] - partsA[i]
	}
	if (preA === preB) return 0
	if (!preA) return -1
	if (!preB) return 1
	return preA < preB ? 1 : -1
}

/** Versions that have a file, newest first. */
export function changelogVersions(dir = CHANGELOG_DIR) {
	if (!fs.existsSync(dir)) return []
	return fs
		.readdirSync(dir)
		.map((name) => name.match(VERSION_FILE)?.[1])
		.filter(Boolean)
		.sort(compareVersionsDescending)
}

/** Every release with notes, newest first: what the app's Changelog page shows. */
export function loadChangelog(dir = CHANGELOG_DIR) {
	return changelogVersions(dir)
		.map((version) => {
			const { title, date, notes } = parseChangelogFile(
				readChangelogFile(version, dir)
			)
			return { version, title, date, notes }
		})
		.filter((entry) => entry.notes)
}

// Markdown the in-app notes parser (frontend/src/lib/release-notes.ts) has no
// rule for; it would show up as literal text.
const UNRENDERABLE = [
	[/^\s*>/, 'blockquotes and callouts'],
	[/^\s*\|/, 'tables'],
	[/!\[[^\]]*\]\(/, 'images'],
	[/^\s*<\/?[a-z!]/i, 'raw HTML'],
	[/^\s*(```|~~~)/, 'code fences'],
]

/** Lines the app cannot render, as `{ line, reason }` (1-based). */
export function lintChangelogEntry(text) {
	const problems = []
	text.split(/\r?\n/).forEach((content, index) => {
		const hit = UNRENDERABLE.find(([pattern]) => pattern.test(content))
		if (hit) problems.push({ line: index + 1, reason: hit[1] })
	})
	return problems
}

/** Why `version` cannot be released as-is; empty when its entry is fine. */
export function changelogProblems(version, dir = CHANGELOG_DIR) {
	const file = path.relative(process.cwd(), changelogPath(version, dir))
	const text = readChangelogFile(version, dir)
	const entry = text === null ? null : splitChangelogFile(text)
	if (!entry?.notes) {
		return [`${file} is missing or empty: write this release's notes there`]
	}
	const problems = entry.unknownKeys.map(
		(key) => `${file}: unknown header key "${key}" (use title or date)`
	)
	if (entry.date && !/^\d{4}-\d{2}-\d{2}$/.test(entry.date)) {
		problems.push(`${file}: date "${entry.date}" is not YYYY-MM-DD`)
	}
	for (const { line, reason } of lintChangelogEntry(entry.notes)) {
		problems.push(
			`${file}:${line + entry.offset}: ${reason} are not rendered in the app`
		)
	}
	return problems
}

/**
 * Puts the entry for the manifest's version into its `notes`, which is what
 * the app shows for a pending update. Returns whether the manifest changed.
 */
export function applyManifestNotes(manifest, dir = CHANGELOG_DIR) {
	const version = String(manifest.version ?? '').replace(/^v/, '')
	const entry = readChangelogEntry(version, dir)
	if (!entry) {
		throw new Error(`${changelogPath(version, dir)} is missing or empty`)
	}
	if (manifest.notes === entry) return false
	manifest.notes = entry
	return true
}
