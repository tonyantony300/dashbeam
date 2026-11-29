import { useEffect, useRef, useState } from 'react'
import { invoke } from '@/lib/platform-api'
import type { PathSizes } from '@/lib/selection-summary'

const SIZE_BATCH = 32

/** MIME type and size of every selected path. Folder sizes include contents. */
export function useSelectionDetails(paths: string[]) {
	const [mimeTypes, setMimeTypes] = useState<Record<string, string>>({})
	const [sizes, setSizes] = useState<PathSizes>({})
	const measured = useRef(new Set<string>())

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

	useEffect(() => {
		// Forget removed paths so that adding one again measures it again.
		const selected = new Set(paths)
		for (const path of measured.current) {
			if (!selected.has(path)) measured.current.delete(path)
		}

		const pending = paths.filter((path) => !measured.current.has(path))
		for (const path of pending) measured.current.add(path)

		void (async () => {
			for (let start = 0; start < pending.length; start += SIZE_BATCH) {
				const batch = pending.slice(start, start + SIZE_BATCH)
				const results = await Promise.all(
					batch.map(async (path) => {
						try {
							const size = await invoke<number>('get_file_size', { path })
							return [path, size] as const
						} catch {
							return [path, null] as const
						}
					})
				)
				setSizes((previous) => ({
					...previous,
					...Object.fromEntries(results),
				}))
			}
		})()
	}, [paths])

	return { mimeTypes, sizes }
}
