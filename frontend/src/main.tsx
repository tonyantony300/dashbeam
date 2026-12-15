import 'app-polyfills'
import React from 'react'
import ReactDOM from 'react-dom/client'
import { RouterProvider } from 'react-router-dom'
import './index.css'
import './i18n'
import { AppProviders } from './components/layouts/AppProviders'
import { initializePlatformStyles } from './lib/platformStyles'
import { initializeSafeAreaInsets } from './lib/safeArea'
import { routers } from './routes/routes.tsx'

initializePlatformStyles()
initializeSafeAreaInsets()

ReactDOM.createRoot(document.getElementById('root')!).render(
	<React.StrictMode>
		<AppProviders>
			<RouterProvider router={routers} />
		</AppProviders>
	</React.StrictMode>
)
