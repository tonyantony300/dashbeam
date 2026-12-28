import type { AppTheme } from '@/types/app'
import { resolveColorMode } from '@/types/app'
import { IS_ANDROID, IS_LINUX } from './platform'
import { invoke } from './platform-api'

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
 * Hands the theme's background to the native window, which remembers it for the
 * next launch. On Android the first call also takes the launch screen down.
 * See src-tauri/src/first_paint.rs.
 */
export function syncWindowSurface(theme: AppTheme): void {
	if (!IS_LINUX && !IS_ANDROID) return

	const color = readBackground() ?? [255, 255, 255]
	const dark = theme === 'auto' ? null : resolveColorMode(theme) === 'dark'
	invoke('sync_window_surface', { surface: { color, dark } }).catch((error) => {
		console.error('Failed to sync the window surface:', error)
	})
}
