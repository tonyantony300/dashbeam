// First, so the translations load while the rest of the bundle is evaluated.
import { translationsReady } from './i18n/setup'
import React from 'react'
import ReactDOM from 'react-dom/client'
import { RouterProvider } from 'react-router-dom'
import './index.css'
import { applyTheme } from './lib/apply-theme'
import { initializePlatformStyles } from './lib/platformStyles'
import { initializeSafeAreaInsets } from './lib/safeArea'
import { prefetchPages, routerReady, routers } from './routes/routes.tsx'
import { prefetchPulseAnimation } from './components/common/PulseAnimation'
import { AppProviders } from './components/layouts/AppProviders'
import { useThemeStore } from './store'

// Before the first render, so nothing is ever drawn in the wrong theme.
applyTheme(useThemeStore.getState().activeTheme)
initializePlatformStyles()
initializeSafeAreaInsets()

void Promise.all([translationsReady, routerReady()]).then(() => {
	ReactDOM.createRoot(document.getElementById('root')!).render(
		<React.StrictMode>
			<AppProviders>
				<RouterProvider router={routers} />
			</AppProviders>
		</React.StrictMode>
	)

	// Leaves the first frames alone, yet is done before most first clicks.
	setTimeout(() => {
		prefetchPages()
		prefetchPulseAnimation()
	}, 1000)
})
