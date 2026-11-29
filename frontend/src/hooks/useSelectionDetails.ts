import { useEffect, useRef, useState } from 'react'
import { invoke } from '@/lib/platform-api'
import { measureInBatches, type PathSizes } from '@/lib/selection-summary'

const SIZE_BATCH = 32

/** MIME type and size of every selected path. Folder sizes include contents. */
export function useSelectionDetails(paths: string[]) {
	const [mimeTypes, setMimeTypes] = useState<Record<string, string>>({})
	const [sizes, setSizes] = useState<PathSizes>({})
	// Which effect run is measuring each selected path.
	const measured = useRef(new Map<string, number>())
	const runs = useRef(0)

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

	// Closing the summary abandons the lookups that have not started.
	useEffect(() => () => measured.current.clear(), [])

	useEffect(() => {
		// Forget removed paths so that adding one again measures it again.
		const selected = new Set(paths)
		for (const path of measured.current.keys()) {
			if (!selected.has(path)) measured.current.delete(path)
		}

		const run = ++runs.current
		const pending = paths.filter((path) => !measured.current.has(path))
		for (const path of pending) measured.current.set(path, run)

		void measureInBatches(
			pending,
			SIZE_BATCH,
			(path) => measured.current.get(path) === run,
			async (path) => {
				try {
					return await invoke<number>('get_file_size', { path })
				} catch {
					return null
				}
			},
			(results) =>
				setSizes((previous) => ({
					...previous,
					...Object.fromEntries(results),
				}))
		)
	}, [paths])

	return { mimeTypes, sizes }
}
