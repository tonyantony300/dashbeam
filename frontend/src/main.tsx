import React from 'react'
import ReactDOM from 'react-dom/client'
import { RouterProvider } from 'react-router-dom'
import './index.css'
import './i18n'
import { applyTheme } from './lib/apply-theme'
import { initializePlatformStyles } from './lib/platformStyles'
import { initializeSafeAreaInsets } from './lib/safeArea'
import { routers } from './routes/routes.tsx'
import { AppProviders } from './components/layouts/AppProviders'
import { useThemeStore } from './store'

// Before the first render, so nothing is ever drawn in the wrong theme.
applyTheme(useThemeStore.getState().activeTheme)
initializePlatformStyles()
initializeSafeAreaInsets()

ReactDOM.createRoot(document.getElementById('root')!).render(
	<React.StrictMode>
		<AppProviders>
			<RouterProvider router={routers} />
		</AppProviders>
	</React.StrictMode>
)
