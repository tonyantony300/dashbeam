import React from 'react'
import ReactDOM from 'react-dom/client'
import { RouterProvider } from 'react-router-dom'
import '@fontsource-variable/geist'
import '@fontsource-variable/geist-mono'
import './index.css'
import './i18n'
import { initializePlatformStyles } from './lib/platformStyles'
import { initializeSafeAreaInsets } from './lib/safeArea'
import { routers } from './routes/routes.tsx'
import { AppProviders } from './components/layouts/AppProviders'

initializePlatformStyles()
initializeSafeAreaInsets()

ReactDOM.createRoot(document.getElementById('root')!).render(
	<React.StrictMode>
		<AppProviders>
			<RouterProvider router={routers} />
		</AppProviders>
	</React.StrictMode>
)
