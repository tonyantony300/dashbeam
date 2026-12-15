import path from 'node:path'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'
import { loadChangelog } from './scripts/changelog.js'

const tauriDevHost = process.env.TAURI_DEV_HOST

export default defineConfig(({ mode }) => {
	const isWeb = mode === 'web'
	const isAndroid = process.env.TAURI_ENV_PLATFORM === 'android'
	const webBase = process.env.WEB_BASE ?? '/'

	return {
		plugins: [react()],
		base: isWeb ? webBase : '/',
		build: {
			// Android 9 devices may still use the system WebView 66.
			// Keep the modern default for desktop and web builds.
			target: isAndroid ? 'chrome66' : 'baseline-widely-available',
		},
		root: path.resolve(__dirname, './frontend'),
		resolve: {
			alias: {
				'@': path.resolve(__dirname, './frontend/src'),
				'app-polyfills': isAndroid
					? path.resolve(__dirname, './frontend/src/lib/polyfills-android.ts')
					: path.resolve(__dirname, './frontend/src/lib/polyfills-empty.ts'),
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
