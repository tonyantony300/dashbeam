import {
	IS_IOS,
	IS_LINUX,
	IS_MACOS,
	IS_MOBILE,
	IS_TAURI,
	IS_WEB,
	IS_WINDOWS,
} from './platform'

/** Max width for the framed web app shell (Tauri default window is 1024). */
export const WEB_APP_MAX_WIDTH = 1024
export const WEB_APP_MAX_HEIGHT = 660
export const WEB_APP_PORTAL_ID = 'web-app-portal'

export function getWebAppOverlayContainer(): HTMLElement | undefined {
	if (!IS_WEB) {
		return undefined
	}
	return document.getElementById(WEB_APP_PORTAL_ID) ?? undefined
}

export function getPlatformAlpha(): number {
	if (!IS_TAURI) return 1

	if (IS_MACOS) return 0.4

	if (IS_WINDOWS || IS_LINUX) return 1

	return 1
}

export function initializePlatformStyles(): void {
	const root = document.documentElement

	if (IS_WEB) {
		document.body.classList.add('web-app-shell')
		root.style.setProperty('--web-app-max-width', `${WEB_APP_MAX_WIDTH}px`)
		root.style.setProperty('--web-app-max-height', `${WEB_APP_MAX_HEIGHT}px`)
	}

	if (IS_TAURI && IS_MACOS) {
		root.style.setProperty('--body-bg', 'transparent')
	}

	if (IS_MOBILE) disablePageZoom(root)
}

/**
 * The phone apps are a fixed UI, so pinch and double-tap must not zoom it.
 * Also stops iOS zooming into a focused field. The web build keeps zoom,
 * which mobile browsers need for accessibility.
 */
function disablePageZoom(root: HTMLElement): void {
	document
		.querySelector('meta[name="viewport"]')
		?.setAttribute(
			'content',
			'width=device-width, initial-scale=1, maximum-scale=1, user-scalable=no, viewport-fit=cover'
		)
	root.style.touchAction = 'pan-x pan-y'
	if (IS_IOS) {
		// WebKit's own pinch event, which the viewport limits don't always stop.
		document.addEventListener(
			'gesturestart',
			(event) => event.preventDefault(),
			{
				passive: false,
			}
		)
	}
}
