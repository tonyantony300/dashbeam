import { useEffect, useState } from 'react'

/**
 * Height of the area the on-screen keyboard leaves visible, in px, or null
 * where the browser doesn't report it. A full-screen surface sized with this
 * ends above the keyboard instead of underneath it.
 */
export function useVisualViewportHeight(enabled = true): number | null {
	const [height, setHeight] = useState<number | null>(null)

	useEffect(() => {
		const viewport = window.visualViewport
		if (!enabled || !viewport) {
			setHeight(null)
			return
		}
		const update = () => setHeight(Math.round(viewport.height))
		update()
		viewport.addEventListener('resize', update)
		return () => viewport.removeEventListener('resize', update)
	}, [enabled])

	return height
}
