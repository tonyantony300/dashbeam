import { useEffect, useState } from 'react'

const QUERY = '(max-width: 639px)'

/** True under 640px, where the rail gives way to the tab bar (DESIGN.md §5). */
export function useIsCompact(): boolean {
	const [compact, setCompact] = useState(
		() => typeof window !== 'undefined' && window.matchMedia(QUERY).matches
	)
	useEffect(() => {
		const mql = window.matchMedia(QUERY)
		const onChange = () => setCompact(mql.matches)
		mql.addEventListener('change', onChange)
		return () => mql.removeEventListener('change', onChange)
	}, [])
	return compact
}
