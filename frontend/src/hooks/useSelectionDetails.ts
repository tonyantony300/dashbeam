import { useEffect, useRef, useState } from 'react'
import { invoke } from '@/lib/platform-api'
import { measureInBatches, type PathSizes } from '@/lib/selection-summary'

const SIZE_BATCH = 32

// Sizes of the current selection, kept so that sharing does not measure again.
const measuredSizes = new Map<string, number>()

export const getMeasuredSize = (path: string) => measuredSizes.get(path)

// Shared by every mount, so a remount never reuses the id of a walk still running.
let lastRun = 0

const lookupId = (run: number, path: string) => `${run}:${path}`

const cancelLookups = (ids: string[]) => {
	if (ids.length) void invoke('cancel_file_size', { ids }).catch(() => {})
}

/** MIME type and size of every selected path. Folder sizes include contents. */
export function useSelectionDetails(paths: string[]) {
	const [mimeTypes, setMimeTypes] = useState<Record<string, string>>({})
	const [sizes, setSizes] = useState<PathSizes>({})
	// Which effect run is measuring each selected path.
	const measured = useRef(new Map<string, number>())
	// Ids of the size lookups that have not returned yet.
	const inFlight = useRef(new Set<string>())

	useEffect(() => {
		if (!paths.length) {
			setMimeTypes({})
			return
		}

		let mounted = true
		void (async () => {
			try {
				const result = await invoke<(string | null)[]>('get_paths_mime_types', {
					paths,
				})
				if (!mounted) return

				const nextMap: Record<string, string> = {}
				for (const [index, path] of paths.entries()) {
					const mimeType = result[index]
					if (mimeType) nextMap[path] = mimeType
				}
				setMimeTypes(nextMap)
			} catch (error) {
				console.error('Failed to resolve mime types for selected paths:', error)
			}
		})()

		return () => {
			mounted = false
		}
	}, [paths])

	// Closing the summary abandons its lookups, including folder walks under way.
	useEffect(
		() => () => {
			measured.current.clear()
			cancelLookups([...inFlight.current])
		},
		[]
	)

	useEffect(() => {
		// Forget removed paths so that adding one again measures it again.
		const selected = new Set(paths)
		const dropped: string[] = []
		for (const [path, run] of measured.current) {
			if (selected.has(path)) continue
			measured.current.delete(path)
			const id = lookupId(run, path)
			if (inFlight.current.has(id)) dropped.push(id)
		}
		cancelLookups(dropped)
		for (const path of measuredSizes.keys()) {
			if (!selected.has(path)) measuredSizes.delete(path)
		}

		const run = ++lastRun
		const pending = paths.filter((path) => !measured.current.has(path))
		for (const path of pending) {
			measured.current.set(path, run)
			measuredSizes.delete(path)
		}

		void measureInBatches(
			pending,
			SIZE_BATCH,
			(path) => measured.current.get(path) === run,
			async (path) => {
				const cancelId = lookupId(run, path)
				inFlight.current.add(cancelId)
				try {
					return await invoke<number>('get_file_size', { path, cancelId })
				} catch {
					return null
				} finally {
					inFlight.current.delete(cancelId)
				}
			},
			(results) => {
				for (const [path, size] of results) {
					if (size !== null) measuredSizes.set(path, size)
				}
				setSizes((previous) => ({
					...previous,
					...Object.fromEntries(results),
				}))
			}
		)
	}, [paths])

	return { mimeTypes, sizes }
}
