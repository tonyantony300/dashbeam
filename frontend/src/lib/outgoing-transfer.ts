/**
 * The outgoing-share lifecycle as plain state transitions. The React and Tauri
 * wiring lives in hooks/useSender.ts; everything here runs against injected
 * dependencies so it can be tested under node:test. Keep it free of runtime
 * imports: type-only imports are fine.
 */
import type { SenderStore } from '../store/sender-store'
import type { TransferMetadata, TransferProgress } from '../types/transfer'
import type { RecordContext, UnfinishedInput } from './resumable-selection'
import type { PeerProgress, TransferCompletion } from './transfer-events'

type Device = { id: string; name: string }
type AlertText = { title: string; description: string }

export interface UnfinishedRecorder {
	add(input: UnfinishedInput, ctx: RecordContext): void
	settle(sentPaths: string[], offeredToId: string | null): void
}

export interface OutgoingTimers {
	setInterval(run: () => void, ms: number): unknown
	clearInterval(handle: unknown): void
	setTimeout(run: () => void, ms: number): void
}

export interface OutgoingTransferDeps {
	store: { getState(): SenderStore }
	unfinished: { getState(): UnfinishedRecorder }
	invoke<T>(command: string, args?: Record<string, unknown>): Promise<T>
	timers: OutgoingTimers
	/** Web file handles vanish on reload, so nothing is recorded there. */
	isWeb: boolean
	sendConfig(): { relay: unknown; discovery: unknown }
	messages: {
		sharingFailed(error: unknown): AlertText
		stopSharingFailed(error: unknown): AlertText
	}
}

export interface OutgoingTransfer {
	onTransferStarted(): void
	onProgress(progress: TransferProgress): void
	onTransferCompleted(completion: TransferCompletion | null): Promise<void>
	onTransferFailed(): void
	/** One recipient's progress or outcome (`peer-progress`). */
	onPeerProgress(progress: PeerProgress): void
	startSharing(): Promise<void>
	stopSharing(): Promise<void>
	/** The current share was offered to a paired or nearby device. */
	markOffered(device: Device): void
	/** Stops the progress loop without touching state (effect cleanup). */
	dispose(): void
}

export function createOutgoingTransfer(
	deps: OutgoingTransferDeps
): OutgoingTransfer {
	const { store, unfinished, invoke, timers } = deps
	let latestProgress: TransferProgress | null = null
	let transferStartTime: number | null = null
	let progressLoop: unknown = null
	let wasManuallyStopped = false
	/** Devices the current share was offered to, by endpoint id. */
	const offered = new Map<string, Device>()

	const stopProgressLoop = () => {
		if (progressLoop !== null) {
			timers.clearInterval(progressLoop)
			progressLoop = null
		}
	}

	/** Pushes the latest progress into the store every 50ms while the view is `view`. */
	const startProgressLoop = (view: 'SHARING' | 'TRANSPORTING') => {
		stopProgressLoop()
		progressLoop = timers.setInterval(() => {
			const state = store.getState()
			if (latestProgress && state.viewState === view) {
				state.setTransferProgress(latestProgress)
			}
		}, 50)
	}

	const recordUnfinished = (
		status: UnfinishedInput['status'],
		device: Device | null
	) => {
		unfinished.getState().add(
			{
				paths: store.getState().selectedPaths,
				endpointId: device?.id ?? null,
				deviceName: device?.name ?? null,
				status,
			},
			{ isWeb: deps.isWeb, now: Date.now() }
		)
	}

	/** One record per offered device, or one device-less record (link sends). */
	const recordForOffers = (status: UnfinishedInput['status']) => {
		if (!offered.size) return recordUnfinished(status, null)
		for (const device of offered.values()) recordUnfinished(status, device)
	}

	/** Completion and failure only count for a transfer that is still running. */
	const isLiveTransfer = (state: SenderStore) =>
		!wasManuallyStopped &&
		state.viewState !== 'IDLE' &&
		Boolean(state.selectedPath) &&
		(state.isBroadcastMode || state.viewState === 'TRANSPORTING')

	const onTransferStarted = () => {
		const state = store.getState()
		transferStartTime = Date.now()
		latestProgress = null
		// Broadcast stays in SHARING; a normal share moves to TRANSPORTING.
		if (!state.isBroadcastMode) state.setViewState('TRANSPORTING')
		state.setTransferProgress(null)
		state.setTransferMetadata(null)
		wasManuallyStopped = false
		startProgressLoop(state.isBroadcastMode ? 'SHARING' : 'TRANSPORTING')
	}

	const onProgress = (progress: TransferProgress) => {
		const state = store.getState()
		const canAccept =
			state.viewState === 'TRANSPORTING' ||
			(state.isBroadcastMode && state.viewState === 'SHARING')
		if (!canAccept) return
		latestProgress = progress
		// The engine emits transfer-started once per share, so a later broadcast
		// receiver restarts the loop that completion or failure cleared.
		if (state.isBroadcastMode && progressLoop === null) {
			startProgressLoop('SHARING')
		}
	}

	const onTransferCompleted = async (completion: TransferCompletion | null) => {
		const state = store.getState()
		if (!isLiveTransfer(state)) return

		stopProgressLoop()
		// A finished send settles its unfinished records, then clears the offers.
		unfinished.getState().settle(state.selectedPaths, null)
		for (const id of offered.keys()) {
			unfinished.getState().settle(state.selectedPaths, id)
		}
		offered.clear()
		if (latestProgress) state.setTransferProgress(latestProgress)

		await new Promise<void>((resolve) => timers.setTimeout(() => resolve(), 10))

		const path = state.selectedPath
		if (!path) {
			console.error(
				'[useSender] transfer-completed: no path available to set metadata'
			)
			return
		}

		const endTime = Date.now()
		// Prefer the engine's wire time: the wall clock here also covers
		// connection setup and the completion debounce.
		const duration =
			completion?.durationMs ??
			(transferStartTime ? endTime - transferStartTime : 0)
		const fileName = path.split('/').pop() || 'Unknown'
		const itemCount = state.selectedPaths.length
		const pathType = state.pathType

		state.setTransferMetadata({
			fileName,
			fileSize: latestProgress?.totalBytes || 0,
			duration,
			startTime: transferStartTime || endTime,
			endTime,
			pathType,
			itemCount,
		})

		if (state.isBroadcastMode) {
			// Broadcast returns to listening after a brief pause, unless this share
			// was stopped in the meantime.
			timers.setTimeout(() => {
				if (store.getState().ticket !== state.ticket) return
				store.getState().resetForBroadcast()
				latestProgress = null
				transferStartTime = null
			}, 2000)
		} else {
			state.setViewState('SUCCESS')
			state.setTransferProgress(null)
		}

		// Only a single item has one exact size to look up.
		if (itemCount <= 1) {
			try {
				const fileSize = await invoke<number>('get_file_size', { path })
				store.getState().setTransferMetadata({
					fileName,
					fileSize,
					duration,
					startTime: transferStartTime || endTime,
					endTime,
					pathType,
					itemCount,
				})
			} catch (error) {
				console.error(
					'[useSender] transfer-completed: failed to get file size:',
					error
				)
			}
		}
	}

	const onTransferFailed = () => {
		const state = store.getState()
		if (!isLiveTransfer(state)) return

		stopProgressLoop()
		const path = state.selectedPath

		// Broadcast goes back to SHARING and does not record an unfinished send.
		if (state.isBroadcastMode) {
			state.resetForBroadcast()
			latestProgress = null
			transferStartTime = null
			return
		}

		const endTime = Date.now()
		const duration = transferStartTime ? endTime - transferStartTime : 0

		recordForOffers('failed')

		if (path) {
			state.setTransferMetadata({
				fileName: path.split('/').pop() || 'Unknown',
				fileSize: 0,
				duration,
				startTime: transferStartTime || endTime,
				endTime,
				wasStopped: true,
				pathType: state.pathType,
				itemCount: state.selectedPaths.length,
			})
			state.setViewState('SUCCESS')
			state.setTransferProgress(null)
		} else {
			console.warn(
				'[useSender] transfer-failed: NO PATH AVAILABLE - this should not happen due to guards!'
			)
		}
	}

	const startSharing = async () => {
		const paths = store.getState().selectedPaths
		if (!paths.length) {
			console.warn(
				'[useSender] startSharing: no selectedPaths, returning early'
			)
			return
		}

		const state = store.getState()
		try {
			state.setViewState('IDLE')
			state.setTransferMetadata(null)
			state.setTransferProgress(null)
			state.setActiveConnectionCount(0)
			transferStartTime = null
			wasManuallyStopped = false
			latestProgress = null
			offered.clear()
			state.clearPeerProgress()

			state.setIsLoading(true)
			const ticket = await invoke<string>('send_items', {
				paths,
				...deps.sendConfig(),
			})
			state.setTicket(ticket)
			state.setViewState('SHARING')
		} catch (error) {
			console.error('[useSender] startSharing: failed:', error)
			store.getState().setPendingSendTarget(null)
			const { title, description } = deps.messages.sharingFailed(error)
			store.getState().showAlert(title, description, 'error')
		} finally {
			store.getState().setIsLoading(false)
		}
	}

	const stopSharing = async () => {
		// Stop ends the progress loop, including one a broadcast left running after completion.
		stopProgressLoop()
		// Broadcast is cleared before the state is read below, so the broadcast
		// branch in the stop path is not taken. This matches the pre-move code.
		store.getState().setIsBroadcastMode(false)
		store.getState().setPendingSendTarget(null)

		try {
			const state = store.getState()
			const wasActiveTransfer =
				state.viewState === 'TRANSPORTING' &&
				!state.transferMetadata?.wasStopped
			const isCompletedTransfer =
				state.viewState === 'SUCCESS' && state.transferMetadata
			const currentSelectedPath = state.selectedPath
			const currentTransferStartTime = transferStartTime

			if (wasActiveTransfer && currentSelectedPath) {
				wasManuallyStopped = true
				stopProgressLoop()

				if (state.isBroadcastMode) {
					// In broadcast mode, reset to SHARING instead of showing SUCCESS
					state.resetForBroadcast()
					latestProgress = null
					transferStartTime = null
				} else {
					const endTime = Date.now()
					const stoppedMetadata: TransferMetadata = {
						fileName: currentSelectedPath.split('/').pop() || 'Unknown',
						fileSize: 0,
						duration: 0,
						startTime: currentTransferStartTime || endTime,
						endTime,
						wasStopped: true,
						pathType: state.pathType,
						itemCount: state.selectedPaths.length,
					}

					state.setTransferMetadata(stoppedMetadata)
					state.setViewState('SUCCESS')
					latestProgress = null
					transferStartTime = null
				}
			}

			if (isCompletedTransfer) {
				wasManuallyStopped = false
				state.resetToIdle()
				transferStartTime = null
				latestProgress = null

				invoke('stop_sharing').catch((error) => {
					console.warn('Background cleanup failed (non-critical):', error)
				})
				return
			}

			// Stopping mid-transfer, or after offering to a device that never finished
			// (often stuck connecting), keeps the selection so it can be resumed.
			if (wasActiveTransfer || offered.size) {
				recordForOffers('paused')
			}
			offered.clear()

			await invoke('stop_sharing')

			// If no active transfer (just sharing, waiting for acceptance), reset to idle
			if (!wasActiveTransfer || !currentSelectedPath) {
				wasManuallyStopped = false
				state.setActiveConnectionCount(0)
				state.resetToIdle()
				transferStartTime = null
				latestProgress = null
				return
			}

			state.setTicket(null)
			state.setSelectedPaths([])
			state.setPathType(null)
			state.setTransferProgress(null)
			transferStartTime = null
			latestProgress = null
		} catch (error) {
			console.error('Failed to stop sharing:', error)
			const { title, description } = deps.messages.stopSharingFailed(error)
			store.getState().showAlert(title, description, 'error')
		}
	}

	const onPeerProgress = (progress: PeerProgress) => {
		const state = store.getState()
		if (!state.ticket) return
		state.setPeerProgress(progress)
		const device = offered.get(progress.endpointId)
		if (progress.state === 'completed') {
			unfinished.getState().settle(state.selectedPaths, device?.id ?? null)
		} else if (progress.state === 'failed') {
			// Also covers broadcast and link recipients: a failed peer is kept for
			// Resume even when the share itself keeps serving others.
			recordUnfinished('failed', device ?? null)
		}
	}

	return {
		onTransferStarted,
		onPeerProgress,
		onProgress,
		onTransferCompleted,
		onTransferFailed,
		startSharing,
		stopSharing,
		markOffered: (device) => {
			offered.set(device.id, device)
		},
		dispose: stopProgressLoop,
	}
}
