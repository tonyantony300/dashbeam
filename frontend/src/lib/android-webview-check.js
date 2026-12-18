// Inlined as a classic script at the top of the page head in Android builds
// only (see androidWebViewCheck in vite.config.ts), so it runs even when the
// WebView is too old to parse the app bundle. Keep it to ES2015 syntax and
// plain DOM APIs: it has to work on WebViews from Android 7.

// biome-ignore lint/correctness/noUnusedVariables: called by the injected script
function checkAndroidWebView(strings, minChrome) {
	const match = /Chrome\/(\d+)/.exec(navigator.userAgent)
	if (!match) return
	const version = Number(match[1])
	if (version >= minChrome) return

	// Same order as resolveLanguage(): saved choice, then system language.
	const aliases = {
		nb: 'no',
		nn: 'no',
		'zh-hk': 'zh-TW',
		'zh-mo': 'zh-TW',
		'zh-hant': 'zh-TW',
	}
	const languages = Object.keys(strings)
	const pick = (tag) => {
		if (!tag) return undefined
		const lower = tag.toLowerCase()
		const parts = lower.split('-')
		for (const lang of languages) {
			if (lang.toLowerCase() === lower) return lang
		}
		for (let i = parts.length; i > 0; i--) {
			const alias = aliases[parts.slice(0, i).join('-')]
			if (alias && strings[alias]) return alias
		}
		for (const lang of languages) {
			if (lang.toLowerCase().split('-')[0] === parts[0]) return lang
		}
		return undefined
	}
	let stored = null
	try {
		stored = localStorage.getItem('altsendme-language')
	} catch (_) {
		// Storage can be unavailable; fall back to the system language.
	}
	const lang =
		(stored && strings[stored] ? stored : pick(navigator.language)) || 'en'
	const text = (key) => {
		const value = strings[lang][key] || strings.en[key]
		return value
			.replace('{{version}}', String(version))
			.replace('{{required}}', String(minChrome))
	}

	const show = () => {
		const overlay = document.createElement('div')
		overlay.setAttribute('role', 'alertdialog')
		overlay.setAttribute('aria-modal', 'true')
		overlay.setAttribute('aria-labelledby', 'webview-check-title')
		overlay.setAttribute('aria-describedby', 'webview-check-body')
		overlay.setAttribute('dir', lang === 'ar' || lang === 'fa' ? 'rtl' : 'ltr')
		// No inset, gap or flex shorthand: none of them exist in old WebViews.
		overlay.style.cssText =
			'position:fixed;top:0;right:0;bottom:0;left:0;z-index:2147483647;' +
			'display:-webkit-box;display:flex;-webkit-box-align:center;align-items:center;' +
			'-webkit-box-pack:center;justify-content:center;padding:24px;' +
			'background:#ffffff;color:#111111;overflow:auto;' +
			'font-family:system-ui,-apple-system,Roboto,sans-serif;'

		const box = document.createElement('div')
		box.style.cssText = 'max-width:420px;text-align:center;'

		const title = document.createElement('h1')
		title.id = 'webview-check-title'
		title.textContent = text('title')
		title.style.cssText = 'font-size:20px;font-weight:600;margin:0 0 12px;'

		const body = document.createElement('p')
		body.id = 'webview-check-body'
		body.textContent = text('body')
		body.style.cssText =
			'font-size:15px;line-height:1.5;margin:0 0 24px;color:#444444;'

		const button = document.createElement('button')
		button.type = 'button'
		button.textContent = text('continue')
		button.style.cssText =
			'font-size:15px;padding:10px 20px;border:1px solid #cccccc;' +
			'border-radius:8px;background:#ffffff;color:#111111;'
		button.addEventListener('click', () => {
			overlay.remove()
		})

		box.appendChild(title)
		box.appendChild(body)
		box.appendChild(button)
		overlay.appendChild(box)
		document.body.appendChild(overlay)
		// TV boxes are driven with a D-pad, so put focus on the only control.
		button.focus()
	}

	if (document.body) show()
	else document.addEventListener('DOMContentLoaded', show)
}
