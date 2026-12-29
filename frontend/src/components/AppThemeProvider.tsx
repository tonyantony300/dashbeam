import { useThemeStore } from '../store'
import { useEffect } from 'react'
import { applyTheme } from '@/lib/apply-theme'
import { syncWindowSurface } from '@/lib/first-paint'

type Props = {
	children: React.ReactNode
}

export function AppThemeProvider({ children }: Props) {
	const theme = useThemeStore((state) => state.activeTheme)

	useEffect(() => {
		const apply = () => {
			applyTheme(theme)
			syncWindowSurface(theme)
		}
		apply()

		if (theme === 'auto') {
			const mq = window.matchMedia('(prefers-color-scheme: dark)')
			mq.addEventListener('change', apply)
			return () => mq.removeEventListener('change', apply)
		}
	}, [theme])

	return <>{children}</>
}
