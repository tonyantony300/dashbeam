// Runs before the first paint, ahead of the bundle: puts the saved theme on the
// document so the outline in index.html has the right colors. apply-theme.ts
// takes over once the bundle runs.
;(() => {
	const linux =
		/Linux/.test(navigator.userAgent) && !/Android/.test(navigator.userAgent)
	if (!linux || !('__TAURI_INTERNALS__' in window)) return

	let theme = 'auto'
	try {
		const saved = JSON.parse(localStorage.getItem('active-theme'))
		theme = saved?.state?.activeTheme ?? theme
	} catch {
		// Unreadable storage: follow the system, as the app does.
	}
	const root = document.documentElement
	const dark =
		theme === 'dark' ||
		(theme === 'auto' &&
			window.matchMedia('(prefers-color-scheme: dark)').matches)
	root.classList.toggle('dark', dark)
	// A named theme brings its own colors, dark or light.
	if (theme !== 'auto' && theme !== 'dark' && theme !== 'light') {
		root.dataset.theme = theme
	}
	root.classList.add('boot')
})()
