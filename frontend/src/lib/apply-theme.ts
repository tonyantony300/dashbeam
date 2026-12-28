import { useThemeStore } from '@/store/theme-store'
import { isNamedTheme, resolveColorMode, type AppTheme } from '@/types/app'

function prefersDarkScheme() {
	return window.matchMedia('(prefers-color-scheme: dark)').matches
}

/** Puts the theme on the document root, where index.css reads it from. */
export function applyTheme(theme: AppTheme): void {
	const resolved = resolveColorMode(theme, prefersDarkScheme())
	const root = document.documentElement

	root.classList.toggle('dark', resolved === 'dark')
	root.classList.toggle('light', resolved === 'light')

	if (isNamedTheme(theme)) {
		root.dataset.theme = theme
	} else {
		delete root.dataset.theme
	}

	useThemeStore.getState().setIsDark(resolved === 'dark')
}
