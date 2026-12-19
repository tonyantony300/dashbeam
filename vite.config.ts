import { defineConfig, type Plugin } from 'vite'
import react from '@vitejs/plugin-react'
import fs from 'node:fs'
import path from 'node:path'
import { loadChangelog } from './scripts/changelog.js'

const tauriDevHost = process.env.TAURI_DEV_HOST

// Lowest Chrome the bundle supports: Vite 8's default build target and
// Tailwind 4's own floor.
const MIN_ANDROID_WEBVIEW_CHROME = 111

// Older Android System WebViews show a blank or broken screen, so Android
// builds start with a plain script that asks the user to update it. It is
// inlined because it has to run even when the bundle cannot be parsed.
function androidWebViewCheck(): Plugin {
	const localesDir = path.resolve(__dirname, './frontend/src/locales')
	return {
		name: 'android-webview-check',
		transformIndexHtml() {
			const strings: Record<string, unknown> = {}
			for (const lang of fs.readdirSync(localesDir)) {
				const file = path.join(localesDir, lang, 'common.json')
				if (!fs.existsSync(file)) continue
				const common = JSON.parse(fs.readFileSync(file, 'utf8'))
				const notice = common.android?.webviewOutdated
				if (notice) strings[lang] = notice
			}
			const source = fs.readFileSync(
				path.resolve(__dirname, './frontend/src/lib/android-webview-check.js'),
				'utf8'
			)
			// Escape "<" so no translation can close the <script> early.
			const args = JSON.stringify(strings).replace(/</g, '\\u003c')
			return [
				{
					tag: 'script',
					children: `${source}\ncheckAndroidWebView(${args}, ${MIN_ANDROID_WEBVIEW_CHROME})\n`,
					injectTo: 'head-prepend',
				},
			]
		},
	}
}

export default defineConfig(({ mode }) => {
	const isWeb = mode === 'web'
	const isAndroid = process.env.TAURI_ENV_PLATFORM === 'android'
	const webBase = process.env.WEB_BASE ?? '/'

	return {
		plugins: [react(), ...(isAndroid ? [androidWebViewCheck()] : [])],
		base: isWeb ? webBase : '/',
		root: path.resolve(__dirname, './frontend'),
		resolve: {
			alias: {
				'@': path.resolve(__dirname, './frontend/src'),
				'lottie-web': 'lottie-web/build/player/lottie_light',
				// Web-only engine: the desktop build resolves it to a stub so it
				// never pulls in the web-only frontend/src/wasm/pkg.
				'wasm-bridge-engine': isWeb
					? path.resolve(__dirname, './frontend/src/wasm/pkg/wasm_bridge.js')
					: path.resolve(__dirname, './frontend/src/wasm/wasm-bridge-stub.ts'),
			},
		},
		define: {
			// Every changelog/<version>.md, newest first, for "What's new" and
			// Settings → Changelog.
			__BUNDLED_CHANGELOG__: JSON.stringify(loadChangelog()),
			'import.meta.env.VITE_APP_PLATFORM': JSON.stringify(
				isWeb ? 'web' : 'tauri'
			),
			'import.meta.env.TAURI_PLATFORM': JSON.stringify(
				process.env.TAURI_ENV_PLATFORM ?? ''
			),
			'import.meta.env.VITE_IS_FLATPAK': JSON.stringify(
				process.env.VITE_IS_FLATPAK ?? ''
			),
			'import.meta.env.VITE_IS_MAC_APP_STORE': JSON.stringify(
				process.env.VITE_IS_MAC_APP_STORE ?? ''
			),
			'import.meta.env.VITE_ANDROID_UPDATE_CHECK': JSON.stringify(
				process.env.VITE_ANDROID_UPDATE_CHECK ?? ''
			),
		},
		// 1. prevent vite from obscuring rust errors
		clearScreen: false,
		// 2. tauri expects a fixed port, fail if that port is not available
		server: {
			port: isWeb ? 3000 : 1420,
			strictPort: true,
			host: isWeb ? false : (tauriDevHost ?? false),
			hmr:
				!isWeb && tauriDevHost
					? {
							protocol: 'ws',
							host: tauriDevHost,
							port: 1421,
						}
					: undefined,
			watch: {
				ignored: ['**/src-tauri/**'],
				usePolling: true,
			},
		},
		preview: {
			port: isWeb ? 3000 : 4173,
			strictPort: true,
		},
	}
})
