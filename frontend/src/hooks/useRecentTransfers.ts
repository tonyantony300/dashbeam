import { useCallback, useEffect, useState } from 'react'
import { IS_TAURI } from '@/lib/platform'
import { listen, type UnlistenFn } from '@/lib/platform-api'
import type {
	TransferHistoryDirection,
	TransferRecord,
} from '@/lib/transfer-history'
import { listTransferHistory } from '@/lib/transfer-history-api'

function startOfToday(): number {
	const now = new Date()
	return new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime()
}

/**
 * Today's finished transfers in one direction, newest first, for the Send and
 * Receive feeds. The running transfer comes from the sender/receiver state,
 * so rows still in progress are left out here.
 */
export function useRecentTransfers(
	direction: TransferHistoryDirection,
	limit = 8
) {
	const [records, setRecords] = useState<TransferRecord[]>([])

	const refresh = useCallback(async () => {
		if (!IS_TAURI) return
		try {
			const rows = await listTransferHistory()
			const since = startOfToday()
			setRecords(
				(rows ?? [])
					.filter(
						(row) =>
							row.direction === direction &&
							row.status !== 'inProgress' &&
							(row.endedAt ?? row.startedAt) >= since
					)
					.sort(
						(a, b) => (b.endedAt ?? b.startedAt) - (a.endedAt ?? a.startedAt)
					)
					.slice(0, limit)
			)
		} catch (error) {
			console.error('Failed to load recent transfers:', error)
		}
	}, [direction, limit])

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

	return { records, refresh }
}

export function formatClock(ms: number): string {
	return new Date(ms).toLocaleTimeString([], {
		hour: '2-digit',
		minute: '2-digit',
	})
}

export function formatEta(progress: {
	bytesTransferred: number
	totalBytes: number
	speedBps: number
}): string | null {
	if (!progress.speedBps || progress.speedBps <= 0) return null
	const left = Math.max(0, progress.totalBytes - progress.bytesTransferred)
	const seconds = Math.round(left / progress.speedBps)
	if (seconds < 60) return `${seconds} s`
	const minutes = Math.round(seconds / 60)
	return minutes < 60 ? `${minutes} min` : `${Math.round(minutes / 60)} h`
}
