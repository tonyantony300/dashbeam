import { useCallback, useEffect, useRef, useState } from 'react'
import { useNodeCapability } from '@/hooks/useNodeCapability'
import { getMeasuredSize } from '@/hooks/useSelectionDetails'
import { useSupportPromptStore } from '@/store/support-prompt-store'
import {
	applyPresencePatch,
	usePairedDeviceEvents,
} from '@/hooks/usePairedDeviceEvents'
import { incrementPairedSendCount } from '@/lib/paired-send-counts'
import {
	inviteNearbyDevice,
	invitePairedDevice,
	isPairedDeviceActive,
	listPairedDevices,
	type PairedDevice,
	sortPairedDevicesForList,
} from '@/lib/pairing-api'
import { IS_ANDROID, IS_PAIRING_CAPABLE, IS_WEB } from '@/lib/platform'
import { getPairedSendCounts } from '@/lib/paired-send-counts'
import { setShareTargets } from '@/plugins/nativeUtils'
import { invoke, listen, type UnlistenFn } from '@/lib/platform-api'
import { createOutgoingTransfer } from '@/lib/outgoing-transfer'
import {
	type UnfinishedSend,
	resumeUnfinishedSend,
} from '@/lib/resumable-selection'
import { mergeRestoredPaths } from '@/lib/selection-summary'
import {
	getWebPreviewErrorMessage,
	isWebPreviewError,
} from '@/lib/web-preview-error'
import { useNearbyStore } from '@/store/nearby-store'
import { useNearbyVerificationStore } from '@/store/nearby-verification-store'
import { toastManager } from '../components/ui/toast'
import { useTranslation } from '../i18n/react-i18next-compat'
import { getDiscoveryConfigArg } from '../lib/discovery'
import { getRelayConfigArg } from '../lib/relay'
import { copyTextToClipboard } from '../lib/utils'
import { useSenderStore } from '../store/sender-store'
import { useUnfinishedSendsStore } from '../store/unfinished-sends-store'
import type { TransferMetadata, TransferProgress } from '../types/transfer'
import type { AlertType } from '../types/ui'
import {
	PEER_PROGRESS,
	parseCompletionPayload,
	parsePeerProgress,
	parseProgressPayload,
} from '../lib/transfer-events'

export type PairedInviteStatus = 'sending' | 'sent' | 'failed'

export interface UseSenderReturn {
	// View state (replaces isSharing, isTransporting, isCompleted)
	viewState: 'IDLE' | 'SHARING' | 'TRANSPORTING' | 'SUCCESS'

	// Derived states for backward compatibility
	isSharing: boolean
	isTransporting: boolean
	isCompleted: boolean

	ticket: string | null
	selectedPaths: string[]
	selectedPath: string | null
	pathType: 'file' | 'directory' | null
	isLoading: boolean
	copySuccess: boolean
	alertDialog: any
	transferMetadata: TransferMetadata | null
	transferProgress: TransferProgress | null
	isBroadcastMode: boolean
	activeConnectionCount: number
	pairedDevices: PairedDevice[]
	isNodeReady: boolean
	isNodeStatusPending?: boolean
	pairedInviteStatus: Record<string, PairedInviteStatus>
	onInvitePairedDevice: (endpointId: string) => Promise<boolean>
	onInviteNearbyDevice: (endpointId: string) => Promise<boolean>

	handleFileSelect: (
		path: string,
		pathType?: 'file' | 'directory'
	) => Promise<void>
	handleFilesSelect: (
		paths: string[],
		pathType?: 'file' | 'directory',
		options?: { replace?: boolean }
	) => Promise<void>
	clearSelectedPath: () => void
	removeSelectedPaths: (paths: string[]) => void
	restoreSelectedPaths: (paths: string[]) => void
	startSharing: () => Promise<void>
	stopSharing: () => Promise<void>
	copyTicket: () => Promise<void>
	showAlert: (title: string, description: string, type?: AlertType) => void
	closeAlert: () => void
	resetForNewTransfer: () => Promise<void>
	resumeSend: (
		send: UnfinishedSend,
		options?: { reportMissing?: () => void }
	) => Promise<boolean>
}

// A share aimed at a device waits this long for presence before it is reported unsent.
const PENDING_SEND_TARGET_WAIT_MS = 30_000

/**
 * Mounted once by SenderProvider. The share lifecycle lives here, not in the
 * Send screen, so a completion that arrives while Settings is open still lands.
 */
export function useSender(): UseSenderReturn {
	const { t } = useTranslation()
	// Read at call time, so alert text follows the current language.
	const translate = useRef(t)
	translate.current = t

	// Get store state and actions
	const {
		viewState,
		ticket,
		selectedPaths,
		selectedPath,
		pathType,
		isLoading,
		copySuccess,
		alertDialog,
		transferMetadata,
		transferProgress,
		isBroadcastMode,
		activeConnectionCount,
		addSelectedPaths,
		removeSelectedPaths: removeSelectedPathsFromStore,
		setSelectedPaths,
		setPathType,
		setCopySuccess,
		setActiveConnectionCount,
		showAlert,
		closeAlert,
	} = useSenderStore()

	const [pairedDevices, setPairedDevices] = useState<PairedDevice[]>([])
	const [pairedInviteStatus, setPairedInviteStatus] = useState<
		Record<string, PairedInviteStatus>
	>({})
	const { isNodeReady, isNodeStatusPending } = useNodeCapability()

	const setInviteStatus = useCallback(
		(endpointId: string, status: PairedInviteStatus | null) => {
			setPairedInviteStatus((prev) => {
				if (status === null) {
					if (!(endpointId in prev)) return prev
					const next = { ...prev }
					delete next[endpointId]
					return next
				}
				return { ...prev, [endpointId]: status }
			})
		},
		[]
	)

	const refreshPairedDevices = useCallback(async () => {
		if (!IS_PAIRING_CAPABLE) {
			setPairedDevices([])
			return
		}
		try {
			setPairedDevices(await listPairedDevices())
		} catch (error) {
			console.error('Failed to load paired devices:', error)
		}
	}, [])

	useEffect(() => {
		void refreshPairedDevices()
	}, [refreshPairedDevices])

	// Most-used paired devices become direct targets in the Android share sheet.
	// Keyed on ids and names so presence updates don't republish.
	const shareTargetsKey = JSON.stringify(
		IS_ANDROID
			? sortPairedDevicesForList(
					pairedDevices.filter(isPairedDeviceActive),
					getPairedSendCounts()
				).map((d) => ({ id: d.endpoint_id, name: d.display_name }))
			: []
	)
	useEffect(() => {
		// shortcut: an empty list is skipped so the pre-load [] doesn't wipe shortcuts; unpairing the
		// last device leaves its shortcut until the next pairing change (it then fails to invite).
		if (!IS_ANDROID || shareTargetsKey === '[]') return
		setShareTargets(JSON.parse(shareTargetsKey)).catch((error) =>
			console.warn('Failed to publish share targets:', error)
		)
	}, [shareTargetsKey])

	useEffect(() => {
		if (!ticket) {
			setPairedInviteStatus({})
		}
	}, [ticket])

	usePairedDeviceEvents({
		onPresence: useCallback((payload) => {
			applyPresencePatch(setPairedDevices, payload)
		}, []),
		onUnpaired: useCallback(() => {}, []),
		onRefresh: refreshPairedDevices,
	})

	// The lifecycle state (progress loop, start time, offer, manual-stop flag) lives in the plain module.
	const [transfer] = useState(() =>
		createOutgoingTransfer({
			store: useSenderStore,
			unfinished: useUnfinishedSendsStore,
			invoke,
			isWeb: IS_WEB,
			timers: {
				setInterval: (run, ms) => setInterval(run, ms),
				clearInterval: (handle) =>
					clearInterval(handle as ReturnType<typeof setInterval>),
				setTimeout: (run, ms) => {
					setTimeout(run, ms)
				},
			},
			sendConfig: () => ({
				relay: getRelayConfigArg(),
				discovery: getDiscoveryConfigArg(),
			}),
			messages: {
				sharingFailed: (error) => ({
					title: translate.current('common:errors.sharingFailed'),
					description: isWebPreviewError(error)
						? getWebPreviewErrorMessage(
								error,
								translate.current('common:webPreview.transferUnavailable')
							)
						: `${translate.current('common:errors.sharingFailedDesc')}: ${error}`,
				}),
				stopSharingFailed: (error) => ({
					title: translate.current('common:errors.stopSharingFailed'),
					description: `${translate.current('common:errors.stopSharingFailedDesc')}: ${error}`,
				}),
			},
		})
	)

	useEffect(() => {
		let disposed = false
		const unlistens: UnlistenFn[] = []

		// Registers in order; a listener that resolves after unmount is dropped at once.
		const subscribe = async (
			event: string,
			handler: (event: { payload: unknown }) => void
		) => {
			const unlisten = await listen(event, handler)
			if (disposed) {
				unlisten()
			} else {
				unlistens.push(unlisten)
			}
		}

		const setupListeners = async () => {
			await subscribe('active-connection-count', (event) => {
				try {
					const count = parseInt(event.payload as string, 10)
					if (!Number.isNaN(count)) {
						setActiveConnectionCount(count)
					}
				} catch (error) {
					console.error('Failed to parse active connection count event:', error)
				}
			})

			await subscribe('device-paired', () => {
				void refreshPairedDevices()
			})

			await subscribe('paired-invite-response', (event) => {
				try {
					const payload =
						typeof event.payload === 'string'
							? (JSON.parse(event.payload) as {
									endpoint_id: string
									response: string
								})
							: (event.payload as {
									endpoint_id: string
									response: string
								})
					if (!payload?.endpoint_id) return
					setInviteStatus(payload.endpoint_id, null)
					if (payload.response === 'declined') {
						useSenderStore.getState().setPeerProgress({
							endpointId: payload.endpoint_id,
							bytes: 0,
							total: 0,
							speedBps: 0,
							state: 'declined',
						})
					}
				} catch {
					// Ignore malformed invite response payloads
				}
			})

			await subscribe('transfer-started', () => {
				transfer.onTransferStarted()
			})

			await subscribe('transfer-progress', (event) => {
				try {
					// The engine already windows the speed and derives the ETA
					// from it; averaging again here only adds lag.
					const progress = parseProgressPayload(event.payload as string)
					if (progress) transfer.onProgress(progress)
				} catch (error) {
					console.error('Failed to parse progress event:', error)
				}
			})

			await subscribe('transfer-completed', (event) => {
				useSupportPromptStore.getState().recordCompletion()
				return transfer.onTransferCompleted(
					parseCompletionPayload(event.payload)
				)
			})

			await subscribe('transfer-failed', () => {
				transfer.onTransferFailed()
			})

			await subscribe(PEER_PROGRESS, (event) => {
				const progress = parsePeerProgress(event.payload)
				if (progress) transfer.onPeerProgress(progress)
			})
		}

		setupListeners().catch((error) => {
			console.error('Failed to set up event listeners:', error)
		})

		return () => {
			disposed = true
			transfer.dispose()
			for (const unlisten of unlistens.splice(0)) {
				unlisten()
			}
		}
	}, [
		transfer,
		setActiveConnectionCount,
		refreshPairedDevices,
		setInviteStatus,
	])

	const handleFilesSelect = async (
		paths: string[],
		providedPathType?: 'file' | 'directory',
		options?: { replace?: boolean }
	) => {
		if (!paths.length) {
			return
		}

		// Only while idle: mid-share, a platform share keeps appending as before.
		const replace =
			Boolean(options?.replace) &&
			useSenderStore.getState().viewState === 'IDLE'
		if (replace) setSelectedPaths(paths)
		else addSelectedPaths(paths)
		const nextSelectedCount = useSenderStore.getState().selectedPaths.length

		if (nextSelectedCount > 1) {
			setPathType(null)
			return
		}

		if (providedPathType) {
			setPathType(providedPathType)
			return
		}

		// A replaced selection's type is stale, so it is checked again.
		if (useSenderStore.getState().pathType && !replace) {
			return
		}

		try {
			const type = await invoke<string>('check_path_type', { path: paths[0] })
			setPathType(type as 'file' | 'directory')
		} catch (error) {
			console.error('Failed to check path type:', error)
			setPathType(null)
		}
	}

	const handleFileSelect = async (
		path: string,
		providedPathType?: 'file' | 'directory'
	) => {
		await handleFilesSelect([path], providedPathType)
	}

	const clearSelectedPath = () => {
		setSelectedPaths([])
		setPathType(null)
	}

	const syncPathType = () => {
		const remaining = useSenderStore.getState().selectedPaths

		if (remaining.length === 0) {
			setPathType(null)
			return
		}

		if (remaining.length === 1) {
			invoke<string>('check_path_type', { path: remaining[0] })
				.then((type) => {
					setPathType(type as 'file' | 'directory')
				})
				.catch((error) => {
					console.error('Failed to check path type:', error)
					setPathType(null)
				})
			return
		}

		setPathType(null)
	}

	const removeSelectedPaths = (paths: string[]) => {
		removeSelectedPathsFromStore(paths)
		syncPathType()
	}

	const restoreSelectedPaths = (paths: string[]) => {
		const current = useSenderStore.getState().selectedPaths
		setSelectedPaths(mergeRestoredPaths(paths, current))
		syncPathType()
	}

	const startSharing = transfer.startSharing
	const stopSharing = transfer.stopSharing

	const resetForNewTransfer = async () => {
		await stopSharing()
	}

	const resolveShareTotalSize = async (): Promise<number> => {
		if (transferMetadata?.fileSize) return transferMetadata.fileSize
		try {
			const sizes = await Promise.all(
				selectedPaths.map(
					(path) =>
						// The selection summary has usually measured it already.
						getMeasuredSize(path) ??
						invoke<number>('get_file_size', { path }).catch(() => 0)
				)
			)
			return sizes.reduce((sum, size) => sum + size, 0)
		} catch {
			return 0
		}
	}

	/**
	 * Offers the current share to one device. Paired and Nearby invites both take
	 * this path; each caller supplies only what differs between them.
	 */
	const offerInvite = async (
		endpointId: string,
		invite: {
			name: string
			deliver: typeof invitePairedDevice
			/** Paired only: an inactive or offline device is not offered the share. */
			unreachable: boolean
			deliveryFailure: string
			beforeSend?: () => void
			afterDelivered?: () => void
		}
	): Promise<boolean> => {
		if (!ticket) {
			return false
		}
		if (!isNodeReady) {
			toastManager.add({
				title: t('common:settings.devices.nodeUnavailableTitle'),
				description: t('common:settings.devices.nodeUnavailableHint'),
				type: 'error',
			})
			return false
		}
		if (pairedInviteStatus[endpointId] === 'sending') return false
		const anotherInviteInFlight = Object.entries(pairedInviteStatus).some(
			([id, status]) =>
				id !== endpointId && (status === 'sending' || status === 'sent')
		)
		if (anotherInviteInFlight || pairedInviteStatus[endpointId] === 'sent') {
			return false
		}
		if (invite.unreachable) {
			toastManager.add({
				title: t('common:sender.pairedDevices.inviteFailed'),
				description: t('common:sender.pairedDevices.deviceUnreachable'),
				type: 'error',
			})
			return false
		}
		invite.beforeSend?.()
		const fileCount = Math.max(selectedPaths.length, 1)
		setInviteStatus(endpointId, 'sending')
		try {
			const totalSize = await resolveShareTotalSize()
			const delivered = await invite.deliver(
				endpointId,
				ticket,
				fileCount,
				totalSize
			)
			if (delivered) {
				setInviteStatus(endpointId, 'sent')
				transfer.markOffered({ id: endpointId, name: invite.name })
				toastManager.add({
					title: t('common:sender.pairedDevices.inviteSentTo', {
						name: invite.name,
					}),
					description: t('common:sender.pairedDevices.inviteSentDesc'),
					type: 'success',
				})
				invite.afterDelivered?.()
				return true
			}
			setInviteStatus(endpointId, 'failed')
			toastManager.add({
				title: t('common:sender.pairedDevices.inviteFailed'),
				description: invite.deliveryFailure,
				type: 'error',
			})
			setTimeout(() => setInviteStatus(endpointId, null), 4000)
			return false
		} catch (error) {
			setInviteStatus(endpointId, 'failed')
			toastManager.add({
				title: t('common:sender.pairedDevices.inviteFailed'),
				description: String(error),
				type: 'error',
			})
			setTimeout(() => setInviteStatus(endpointId, null), 4000)
			return false
		}
	}

	const onInvitePairedDevice = async (endpointId: string): Promise<boolean> => {
		const device =
			pairedDevices.find((d) => d.endpoint_id === endpointId) ?? null
		return offerInvite(endpointId, {
			name:
				device?.display_name ?? t('common:sender.pairedDevices.unknownPeer'),
			deliver: invitePairedDevice,
			unreachable:
				device != null && (!isPairedDeviceActive(device) || !device.online),
			deliveryFailure: t('common:sender.pairedDevices.deviceUnreachable'),
			beforeSend: () => incrementPairedSendCount(endpointId),
		})
	}

	const onInviteNearbyDevice = async (endpointId: string): Promise<boolean> => {
		const nearby = useNearbyStore
			.getState()
			.devices.find((d) => d.endpointId === endpointId)
		const name =
			nearby?.displayName ??
			(endpointId
				? `${endpointId.slice(0, 8)}…`
				: t('common:sender.pairedDevices.unknownPeer'))
		return offerInvite(endpointId, {
			name,
			deliver: inviteNearbyDevice,
			unreachable: false,
			deliveryFailure: t('common:settings.devices.nearby.inviteFailed'),
			// The receiver is being asked to check this code against our
			// screen. Only on confirmed delivery — a code for an invite that
			// never arrived is worse than none.
			afterDelivered: () =>
				useNearbyVerificationStore.getState().show({ endpointId, name }),
		})
	}

	/**
	 * Offers a paused, failed or queued send again; the receiver resumes from what
	 * it already has. The Outbox passes its own `reportMissing` to flag the record.
	 */
	const resumeSend = (
		send: UnfinishedSend,
		options: { reportMissing?: () => void } = {}
	) =>
		resumeUnfinishedSend(send, {
			checkPath: (path) => invoke('check_path_type', { path }),
			offer: () => {
				// Kept until the send completes, so a failed start does not lose it.
				setSelectedPaths(send.paths)
				syncPathType()
				setPendingSendTarget(send.endpointId)
				if (!send.endpointId) void startSharing()
			},
			reportMissing:
				options.reportMissing ??
				(() =>
					showAlert(
						t('common:history.row.missingTitle'),
						t('common:sender.unfinished.missingBody'),
						'error'
					)),
		})

	// A share aimed at a device (share-sheet shortcut or Resume) starts and offers itself.
	const pendingSendTarget = useSenderStore((s) => s.pendingSendTarget)
	const setPendingSendTarget = useSenderStore((s) => s.setPendingSendTarget)
	// Presence can arrive after the share starts, so a missing or offline target is waited for.
	const pendingTargetReady = pairedDevices.some(
		(d) =>
			d.endpoint_id === pendingSendTarget && isPairedDeviceActive(d) && d.online
	)
	// If presence never arrives, the invite is reported as not sent; the share screen can still invite by hand.
	// The wait starts once the ticket exists: preparing a large share can take minutes.
	useEffect(() => {
		if (!pendingSendTarget || viewState !== 'SHARING') return
		const timer = setTimeout(() => {
			setPendingSendTarget(null)
			toastManager.add({
				title: t('common:sender.pairedDevices.inviteFailed'),
				description: t('common:sender.pairedDevices.deviceUnreachable'),
				type: 'error',
			})
		}, PENDING_SEND_TARGET_WAIT_MS)
		return () => clearTimeout(timer)
	}, [pendingSendTarget, viewState, setPendingSendTarget, t])
	// biome-ignore lint/correctness/useExhaustiveDependencies: runs on the state it waits for; the handlers are re-created each render
	useEffect(() => {
		if (!pendingSendTarget || isLoading) return
		if (viewState === 'IDLE' && selectedPaths.length) {
			void startSharing()
			return
		}
		if (viewState === 'SHARING' && ticket && pendingTargetReady) {
			setPendingSendTarget(null)
			void onInvitePairedDevice(pendingSendTarget)
		}
	}, [
		pendingSendTarget,
		viewState,
		ticket,
		selectedPaths.length,
		isLoading,
		pendingTargetReady,
	])

	const copyTicket = async () => {
		if (ticket) {
			try {
				await copyTextToClipboard(ticket)
				setCopySuccess(true)
				setTimeout(() => setCopySuccess(false), 2000)
			} catch (error) {
				console.error('Failed to copy ticket:', error)
				showAlert(
					t('common:errors.copyFailed'),
					`${t('common:errors.copyFailedDesc')}: ${error}`,
					'error'
				)
			}
		}
	}

	// Derived states for backward compatibility
	const isSharing = viewState === 'SHARING' || viewState === 'TRANSPORTING'
	const isTransporting = viewState === 'TRANSPORTING'
	const isCompleted = viewState === 'SUCCESS'

	return {
		viewState,
		isSharing,
		isTransporting,
		isCompleted,
		ticket,
		selectedPaths,
		selectedPath,
		pathType,
		isLoading,
		copySuccess,
		alertDialog,
		transferMetadata,
		transferProgress,
		isBroadcastMode,
		activeConnectionCount,
		pairedDevices,
		isNodeReady,
		isNodeStatusPending,
		pairedInviteStatus,
		onInvitePairedDevice,
		onInviteNearbyDevice,

		handleFileSelect,
		handleFilesSelect,
		clearSelectedPath,
		removeSelectedPaths,
		restoreSelectedPaths,
		startSharing,
		stopSharing,
		copyTicket,
		showAlert,
		closeAlert,
		resetForNewTransfer,
		resumeSend,
	}
}
