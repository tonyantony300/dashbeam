import { useCallback, useEffect, useState } from 'react'
import { IS_TAURI } from '@/lib/platform'
import { listen, type UnlistenFn } from '@/lib/platform-api'
import { listTransferHistory } from '@/lib/transfer-history-api'

/** When this device last sent to each peer (lower-cased endpoint id → ms). */
export function useLastSent() {
	const [lastSent, setLastSent] = useState<Record<string, number>>({})

	const refresh = useCallback(async () => {
		if (!IS_TAURI) return
		try {
			const rows = await listTransferHistory()
			const next: Record<string, number> = {}
			for (const row of rows ?? []) {
				if (row.direction !== 'send' || !row.peer?.endpointId) continue
				const id = row.peer.endpointId.toLowerCase()
				const at = row.endedAt ?? row.startedAt
				if (!next[id] || at > next[id]) next[id] = at
			}
			setLastSent(next)
		} catch (error) {
			console.error('Failed to read last-sent times:', error)
		}
	}, [])

	useEffect(() => {
		void refresh()
		let cancelled = false
		let unlisten: UnlistenFn | undefined
		void listen('transfer-history-updated', () => void refresh()).then((fn) => {
			if (cancelled) fn()
			else unlisten = fn
		})
		return () => {
			cancelled = true
			unlisten?.()
		}
	}, [refresh])

	return lastSent
}

/** "15:02" today, "Monday" this week, else a short date. */
export function formatLastSent(ms: number, now = Date.now()): string {
	const date = new Date(ms)
	const today = new Date(now)
	today.setHours(0, 0, 0, 0)
	if (ms >= today.getTime()) {
		return date.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
	}
	if (ms >= today.getTime() - 6 * 86_400_000) {
		return date.toLocaleDateString([], { weekday: 'long' })
	}
	return date.toLocaleDateString([], { day: 'numeric', month: 'short' })
}
