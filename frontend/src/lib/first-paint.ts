import type { AppTheme } from '@/types/app'
import { resolveColorMode } from '@/types/app'
import { IS_ANDROID, IS_LINUX } from './platform'
import { invoke } from './platform-api'

let rendered = false

/**
 * True until the first render is on the page. Entrance animations skip
 * themselves then: starting from `opacity: 0` would make the app's first frame
 * an empty one.
 */
export function isFirstRender(): boolean {
	return !rendered
}

/** The page background as sRGB bytes; themes define it in oklch. */
function readBackground(): number[] | null {
	const canvas = document.createElement('canvas')
	canvas.width = 1
	canvas.height = 1
	const context = canvas.getContext('2d')
	if (!context) return null
	context.fillStyle = getComputedStyle(document.body).backgroundColor
	context.fillRect(0, 0, 1, 1)
	return Array.from(context.getImageData(0, 0, 1, 1).data.slice(0, 3))
}

/**
 * Hands the theme's background to the native window. The first call also tells
 * it there is something to show: Linux keeps the window hidden and Android
 * keeps the launch screen up until then. See src-tauri/src/first_paint.rs.
 *
 * Must not wait for `requestAnimationFrame`: a hidden window has no frames.
 */
export function syncWindowSurface(theme: AppTheme): void {
	rendered = true
	if (!IS_LINUX && !IS_ANDROID) return

	const color = readBackground() ?? [255, 255, 255]
	const dark = theme === 'auto' ? null : resolveColorMode(theme) === 'dark'
	invoke('sync_window_surface', { surface: { color, dark } }).catch((error) => {
		console.error('Failed to sync the window surface:', error)
	})
}
