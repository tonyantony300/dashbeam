import { useEffect, useState } from 'react'

export type VisualViewportBox = { height: number; offsetTop: number }

/**
 * The area the on-screen keyboard leaves visible, in px, or null where the
 * browser doesn't report it. A full-screen surface placed with this ends above
 * the keyboard instead of underneath it.
 *
 * `offsetTop` matters on iOS: the keyboard doesn't shrink the page there, it
 * pans the visible area down, so a surface pinned to the top slides away.
 */
export function useVisualViewportHeight(
	enabled = true
): VisualViewportBox | null {
	const [box, setBox] = useState<VisualViewportBox | null>(null)

	useEffect(() => {
		const viewport = window.visualViewport
		if (!enabled || !viewport) {
			setBox(null)
			return
		}
		const update = () => {
			const height = Math.round(viewport.height)
			const offsetTop = Math.max(0, Math.round(viewport.offsetTop))
			setBox((prev) =>
				prev?.height === height && prev.offsetTop === offsetTop
					? prev
					: { height, offsetTop }
			)
		}
		update()
		viewport.addEventListener('resize', update)
		viewport.addEventListener('scroll', update)
		return () => {
			viewport.removeEventListener('resize', update)
			viewport.removeEventListener('scroll', update)
		}
	}, [enabled])

	return box
}
