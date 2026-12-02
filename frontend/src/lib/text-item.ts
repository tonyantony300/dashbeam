/** Largest text shown as a message; mirrors `MAX_MESSAGE_BYTES` in the engine. */
export const MAX_MESSAGE_BYTES = 64 * 1024

/** Share kind the engine uses for one short text message. */
export const KIND_TEXT = 'text'

const MAX_NAME_CHARS = 40
const FALLBACK_NAME = 'Message'
const WINDOWS_RESERVED = /^(con|prn|aux|nul|com\d|lpt\d)$/i

export function textByteLength(text: string): number {
	return new TextEncoder().encode(text).length
}

/**
 * File name for a text item: its first non-empty line, made safe for every
 * filesystem. Mirrors `text_item_file_name` in `engine/native`.
 */
export function textItemFileName(text: string): string {
	const firstLine =
		text
			.split(/\r?\n/)
			.map((line) => line.trim())
			.find((line) => line.length > 0) ?? ''

	const cleaned = firstLine
		// biome-ignore lint/suspicious/noControlCharactersInRegex: stripping them is the point
		.replace(/[/\\:*?"<>|\u0000-\u001f\u007f-\u009f]/g, ' ')
		.split(/\s+/)
		.filter(Boolean)
		.join(' ')
	const capped = Array.from(cleaned).slice(0, MAX_NAME_CHARS).join('')
	const stem = capped.replace(/^[. ]+|[. ]+$/g, '')

	return `${!stem || WINDOWS_RESERVED.test(stem) ? FALLBACK_NAME : stem}.txt`
}

/** One line of the text for lists and previews. */
export function textSnippet(text: string, maxChars = 160): string {
	const flat = text.split(/\s+/).filter(Boolean).join(' ')
	const chars = Array.from(flat)
	return chars.length > maxChars
		? `${chars.slice(0, maxChars).join('')}…`
		: flat
}

/**
 * The text a selection sends as a message, or null when it goes as files:
 * a message is exactly one text item small enough for receivers to show.
 */
export function messageTextForSelection(
	selectedPaths: readonly string[],
	textItems: Readonly<Record<string, string>>
): string | null {
	if (selectedPaths.length !== 1) return null
	const text = textItems[selectedPaths[0] ?? '']
	if (text === undefined) return null
	return textByteLength(text) <= MAX_MESSAGE_BYTES ? text : null
}

/**
 * Received bytes as message text, or null when they must be saved as files.
 * The sender's "this is a message" flag is only a hint.
 */
export function decodeMessage(
	files: readonly { bytes: Uint8Array }[]
): string | null {
	if (files.length !== 1) return null
	const bytes = files[0]!.bytes
	if (bytes.length > MAX_MESSAGE_BYTES) return null
	try {
		return new TextDecoder('utf-8', { fatal: true }).decode(bytes)
	} catch {
		return null
	}
}

const URL_PATTERN = /https?:\/\/[^\s<>"']+/g

export type TextSegment =
	| { type: 'text'; value: string }
	| { type: 'link'; value: string }

/** Splits text into plain runs and http(s) links, for rendering. */
export function linkifyText(text: string): TextSegment[] {
	const segments: TextSegment[] = []
	let cursor = 0
	for (const match of text.matchAll(URL_PATTERN)) {
		// Sentence punctuation after a URL is rarely part of it.
		const url = match[0].replace(/[.,;:!?)\]}]+$/, '')
		const start = match.index ?? 0
		if (!url) continue
		if (start > cursor) {
			segments.push({ type: 'text', value: text.slice(cursor, start) })
		}
		segments.push({ type: 'link', value: url })
		cursor = start + url.length
	}
	if (cursor < text.length) {
		segments.push({ type: 'text', value: text.slice(cursor) })
	}
	return segments
}
