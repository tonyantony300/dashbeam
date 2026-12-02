import { useCallback, useEffect, useMemo, useState } from 'react'
import { useNavigate } from 'react-router-dom'
import { ScreenShell } from '@/components/layouts/ScreenShell'
import {
	type HistoryEntry,
	HistoryEmpty,
	HistoryList,
} from '@/components/sections/HistoryList'
import { StatusNotice } from '@/components/sections/StatusNotice'
import { useSenderContext } from '@/components/sender/SenderProvider'
import { toastManager } from '@/components/ui/toast'
import { useTranslation } from '@/i18n'
import { resolveAndroidOpenTarget } from '@/lib/history-open-target'
import { listPairedDevices } from '@/lib/pairing-api'
import { IS_ANDROID, IS_IOS, IS_PAIRING_CAPABLE } from '@/lib/platform'
import { listen, revealItemInDir } from '@/lib/platform-api'
import { formatReceiveSavePath } from '@/lib/receive-save-path'
import { resolvePeerLabel, type TransferRecord } from '@/lib/transfer-history'
import {
	listTransferHistory,
	transferOpenTarget,
} from '@/lib/transfer-history-api'
import { openDownloadFolder, openDownloadTarget } from '@/plugins/nativeUtils'

type KnownDevice = {
	endpoint_id: string
	display_name: string
}

const tones = {
	completed: 'success',
	inProgress: 'muted',
	failed: 'error',
	cancelled: 'muted',
	interrupted: 'warning',
} as const

/** Rows recorded before source paths were kept cannot be resumed. */
const canResume = (record: TransferRecord) =>
	record.direction === 'send' &&
	!!record.sourcePaths?.length &&
	['failed', 'interrupted', 'cancelled'].includes(record.status)

/** Records plus paired-device names, re-read whenever the shell announces a finished transfer. */
export function useTransferRecords() {
	const [records, setRecords] = useState<TransferRecord[]>([])
	const [devices, setDevices] = useState<KnownDevice[]>([])
	const [isLoading, setIsLoading] = useState(true)

	const refresh = useCallback(async () => {
		setRecords(await listTransferHistory())
	}, [])

	useEffect(() => {
		let cancelled = false
		void (async () => {
			try {
				const known = IS_PAIRING_CAPABLE
					? ((await listPairedDevices().catch(() => [])) as KnownDevice[])
					: []
				if (!cancelled) setDevices(known)
				await refresh()
			} catch (error) {
				console.error('Failed to load transfer history:', error)
			} finally {
				if (!cancelled) setIsLoading(false)
			}
		})()
		let unlisten: (() => void) | undefined
		void listen('transfer-history-updated', () => {
			refresh().catch((error) => console.error(error))
		}).then((fn) => {
			if (cancelled) fn()
			else unlisten = fn
		})
		return () => {
			cancelled = true
			unlisten?.()
		}
	}, [refresh])

	return { records, devices, isLoading }
}

/** History rows grouped by day, with open (received) and resume (failed send) wired in. Also used for "Today" on Send. */
export function useHistoryGroups() {
	const { t } = useTranslation()
	const { records, devices, isLoading } = useTransferRecords()
	const [missing, setMissing] = useState<TransferRecord | null>(null)
	const navigate = useNavigate()
	const { resumeSend } = useSenderContext()

	/** A send that stopped is offered again from the paths its row kept. */
	const resume = useCallback(
		(record: TransferRecord) =>
			void resumeSend({
				id: record.id,
				paths: record.sourcePaths ?? [],
				endpointId:
					record.peerCount > 1 ? null : (record.peer?.endpointId ?? null),
				deviceName: record.peer?.displayName ?? null,
				status: 'failed',
				at: record.startedAt,
			}).then((offered) => offered && navigate('/')),
		[resumeSend, navigate]
	)

	// Same open rules as routes/history.tsx: Android follows the recorded
	// target; elsewhere the destination is checked before revealing it.
	const open = useCallback(
		async (record: TransferRecord) => {
			setMissing(null)
			try {
				if (IS_ANDROID) {
					const target = resolveAndroidOpenTarget(record)
					if (!target) return setMissing(record)
					if (target.kind === 'folder') await openDownloadFolder(target.treeUri)
					else await openDownloadTarget('', target.relativePath)
					return
				}
				const path = await transferOpenTarget(record.id)
				if (!path) return setMissing(record)
				if (IS_IOS) await openDownloadTarget(path)
				else await revealItemInDir(path)
			} catch (error) {
				console.error(error)
				toastManager.add({
					title: t('common:history.row.openFailed'),
					type: 'error',
				})
			}
		},
		[t]
	)

	const groups = useMemo(() => {
		const byDay = new Map<string, HistoryEntry[]>()
		for (const rec of records) {
			const at = new Date(rec.startedAt)
			const day = at.toLocaleDateString(undefined, { dateStyle: 'medium' })
			const name =
				rec.peerCount > 1
					? t('common:history.row.devices', { count: rec.peerCount })
					: (resolvePeerLabel(rec, devices) ??
						t('common:history.row.unknownDevice'))
			const entry: HistoryEntry = {
				id: rec.id,
				direction: rec.direction === 'receive' ? 'in' : 'out',
				title:
					rec.itemCount > 1
						? `${rec.rootName} + ${rec.itemCount - 1}`
						: rec.rootName || t('common:history.row.unknownItem'),
				who: {
					name,
					type: rec.peerCount > 1 ? undefined : rec.peer?.deviceType,
				},
				when: at.toLocaleTimeString(undefined, { timeStyle: 'short' }),
				status: t(`common:history.status.${rec.status}`),
				tone: tones[rec.status],
				onClick:
					rec.direction === 'receive'
						? () => void open(rec)
						: canResume(rec)
							? () => resume(rec)
							: undefined,
			}
			byDay.set(day, [...(byDay.get(day) ?? []), entry])
		}
		return [...byDay].map(([day, entries]) => ({ day, entries }))
	}, [records, devices, open, resume, t])

	return { groups, missing, isLoading }
}

export function HistoryPage2() {
	const { t } = useTranslation()
	const { groups, missing, isLoading } = useHistoryGroups()

	return (
		<ScreenShell title={t('common:history.title')} back nav="send">
			{missing && (
				<StatusNotice
					tone="warning"
					title={t('common:history.row.missingTitle')}
				>
					{t('common:history.row.missingBody', {
						path:
							formatReceiveSavePath(missing.savePath ?? '') ||
							t('common:history.row.unknownDestination'),
					})}
				</StatusNotice>
			)}
			{!isLoading && groups.length === 0 ? (
				<HistoryEmpty />
			) : (
				<HistoryList groups={groups} />
			)}
		</ScreenShell>
	)
}
