export type FileCategory =
	| 'folders'
	| 'photos'
	| 'videos'
	| 'audio'
	| 'documents'
	| 'archives'
	| 'other'

export type SelectionSort = 'added' | 'name' | 'size'

/** Bytes per path. `null` means measuring failed, a missing key means pending. */
export type PathSizes = Record<string, number | null | undefined>

export const getPathBaseName = (path: string) => {
	const normalized = path.replace(/\\/g, '/').replace(/\/+$/, '')
	return normalized.split('/').pop() || path
}

// Extensions win over MIME types: camera RAW files and `.ts` are misreported.
const EXTENSIONS: [FileCategory, string][] = [
	[
		'photos',
		'jpg jpeg png gif webp heic heif avif bmp tif tiff svg dng cr2 cr3 nef arw raf rw2 orf',
	],
	['videos', 'mp4 mov mkv avi webm m4v mts m2ts wmv flv mpeg mpg 3gp ogv'],
	['audio', 'mp3 wav flac aac m4a ogg opus aiff'],
	['documents', 'pdf doc docx xls xlsx ppt pptx txt md csv rtf odt ods odp'],
	['archives', 'zip rar 7z tar gz tgz bz2 xz'],
	['other', 'ts'],
]

export function getFileCategory(
	mimeType: string | undefined,
	name: string
): FileCategory {
	if (
		mimeType === 'inode/directory' ||
		mimeType === 'application/x-iroh-collection'
	) {
		return 'folders'
	}

	const extension = name.includes('.')
		? (name.split('.').pop() ?? '').toLowerCase()
		: ''
	const byExtension = EXTENSIONS.find(([, list]) =>
		list.split(' ').includes(extension)
	)
	if (byExtension) return byExtension[0]

	if (mimeType?.startsWith('image/')) return 'photos'
	if (mimeType?.startsWith('video/')) return 'videos'
	if (mimeType?.startsWith('audio/')) return 'audio'
	if (mimeType?.startsWith('text/')) return 'documents'
	return 'other'
}

// A fixed order keeps groups in place while files are removed.
const CATEGORY_ORDER: FileCategory[] = [
	'folders',
	'photos',
	'videos',
	'audio',
	'documents',
	'archives',
	'other',
]

/** Categories present in the selection, each keeping the order of `paths`. */
export function groupByCategory(
	paths: string[],
	mimeTypes: Record<string, string>
): [FileCategory, string[]][] {
	const groups = new Map<FileCategory, string[]>()
	for (const path of paths) {
		const category = getFileCategory(mimeTypes[path], getPathBaseName(path))
		const group = groups.get(category)
		if (group) group.push(path)
		else groups.set(category, [path])
	}
	return CATEGORY_ORDER.flatMap((category) => {
		const group = groups.get(category)
		return group ? [[category, group] as [FileCategory, string[]]] : []
	})
}

/**
 * Files to draw as the summary's icons: one of each type first, most common
 * type leading, then more of the same until `max`.
 */
export function pickPreviewPaths(
	groups: [FileCategory, string[]][],
	max = 3
): string[] {
	const bySize = [...groups].sort((a, b) => b[1].length - a[1].length)
	const picked: string[] = []
	const rounds = bySize[0]?.[1].length ?? 0
	for (let round = 0; round < rounds && picked.length < max; round++) {
		for (const [, group] of bySize) {
			const path = group[round]
			if (path !== undefined && picked.length < max) picked.push(path)
		}
	}
	return picked
}

/** `undefined` while any size is pending, `null` if any failed: no partial totals. */
export function totalSize(
	paths: string[],
	sizes: PathSizes
): number | null | undefined {
	let total = 0
	let failed = false
	for (const path of paths) {
		const size = sizes[path]
		if (size === undefined) return undefined
		if (size === null) failed = true
		else total += size
	}
	return failed ? null : total
}

export function filterAndSortPaths(
	paths: string[],
	sizes: PathSizes,
	query: string,
	sort: SelectionSort
): string[] {
	const needle = query.trim().toLocaleLowerCase()
	const matches = paths.filter((path) =>
		getPathBaseName(path).toLocaleLowerCase().includes(needle)
	)
	if (sort === 'name') {
		matches.sort((a, b) =>
			getPathBaseName(a).localeCompare(getPathBaseName(b), undefined, {
				numeric: true,
			})
		)
	}
	if (sort === 'size') {
		matches.sort((a, b) => (sizes[b] ?? -1) - (sizes[a] ?? -1))
	}
	return matches
}

/**
 * Caps how many rows are drawn: takes up to `limit` rows across `lists`, in
 * order. `hasMore` is true when some rows were left out.
 */
export function takeRows(
	lists: string[][],
	limit: number
): { shown: string[][]; hasMore: boolean } {
	let left = limit
	let hasMore = false
	const shown = lists.map((list) => {
		const rows = list.slice(0, left)
		left -= rows.length
		if (rows.length < list.length) hasMore = true
		return rows
	})
	return { shown, hasMore }
}

/**
 * Measures `paths` in batches. `isCurrent` is asked before and after each batch,
 * so a removed path is not measured and an outdated result is not saved.
 */
export async function measureInBatches(
	paths: string[],
	batchSize: number,
	isCurrent: (path: string) => boolean,
	measure: (path: string) => Promise<number | null>,
	save: (results: [string, number | null][]) => void
): Promise<void> {
	for (let start = 0; start < paths.length; start += batchSize) {
		const batch = paths.slice(start, start + batchSize).filter(isCurrent)
		const results = await Promise.all(
			batch.map(
				async (path): Promise<[string, number | null]> => [
					path,
					await measure(path),
				]
			)
		)
		const current = results.filter(([path]) => isCurrent(path))
		if (current.length) save(current)
	}
}

/** Puts an earlier selection back in order, keeping anything added since. */
export function mergeRestoredPaths(
	restored: string[],
	current: string[]
): string[] {
	return [...new Set([...restored, ...current])]
}
