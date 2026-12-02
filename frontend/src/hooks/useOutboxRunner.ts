import { useEffect, useRef } from 'react'
import type { UseSenderReturn } from '@/hooks/useSender'
import { isPairedDeviceActive } from '@/lib/pairing-api'
import { nextDueSend, type UnfinishedSend } from '@/lib/resumable-selection'
import { useCopyProgressStore } from '@/store/copy-progress-store'
import { usePairingDataStore } from '@/store/pairing-data-store'
import { useSenderStore } from '@/store/sender-store'
import { useUnfinishedSendsStore } from '@/store/unfinished-sends-store'

/** An Outbox send nobody accepts is stopped after this, and retried next time. */
const ACCEPT_WAIT_MS = 5 * 60_000
/** Long enough for the success state to be seen before the next send. */
const SETTLE_MS = 2_000

/**
 * Sends queued Outbox records once their device is online, one at a time and
 * only while the sender is idle. It goes through the same Resume path as a
 * tap on Resume (`resumeSend`), so the files are checked first and a missing
 * file flags the record instead of sending. Each record is tried once per
 * online stretch of its device; going offline makes it due again.
 */
export function useOutboxRunner(sender: UseSenderReturn): void {
	const sends = useUnfinishedSendsStore((s) => s.sends)
	const devices = usePairingDataStore((s) => s.devices)
	const viewState = useSenderStore((s) => s.viewState)
	const ticket = useSenderStore((s) => s.ticket)
	const hasSelection = useSenderStore((s) => s.selectedPaths.length > 0)
	const pendingTarget = useSenderStore((s) => s.pendingSendTarget)
	const peerProgress = useSenderStore((s) => s.peerProgress)
	const isCopying = useCopyProgressStore((s) => s.isCopying)
	const tried = useRef(new Set<string>())
	const running = useRef<UnfinishedSend | null>(null)
	const latest = useRef(sender)
	latest.current = sender

	const isOnline = (endpointId: string) =>
		devices.some(
			(d) => d.endpoint_id === endpointId && d.online && isPairedDeviceActive(d)
		)

	// Start the next due send.
	// biome-ignore lint/correctness/useExhaustiveDependencies: isOnline reads `devices`, which is listed
	useEffect(() => {
		for (const send of sends) {
			if (send.endpointId && !isOnline(send.endpointId)) {
				tried.current.delete(send.id)
			}
		}
		const idle =
			viewState === 'IDLE' &&
			!ticket &&
			!hasSelection &&
			!pendingTarget &&
			!isCopying
		if (!sender.isNodeReady || !idle || running.current) return
		const due = nextDueSend(sends, {
			now: Date.now(),
			isOnline,
			tried: tried.current,
		})
		if (!due) return
		tried.current.add(due.id)
		running.current = due
		void latest.current
			.resumeSend(due, {
				reportMissing: () =>
					useUnfinishedSendsStore.getState().markMissing(due.id),
			})
			.then((offered) => {
				if (!offered) running.current = null
			})
	}, [
		sends,
		devices,
		viewState,
		ticket,
		hasSelection,
		pendingTarget,
		isCopying,
		sender.isNodeReady,
	])

	// Finish the running send: back to idle after it ends, stop it if it is
	// declined or never accepted. A stop keeps the record queued.
	useEffect(() => {
		const send = running.current
		if (!send) return
		const reset = () => {
			running.current = null
			void latest.current.resetForNewTransfer()
		}
		if (viewState === 'SUCCESS') {
			const timer = setTimeout(reset, SETTLE_MS)
			return () => clearTimeout(timer)
		}
		if (
			send.endpointId &&
			peerProgress[send.endpointId]?.state === 'declined'
		) {
			reset()
			useUnfinishedSendsStore.getState().remove(send.id)
			return
		}
		if (viewState === 'SHARING') {
			const timer = setTimeout(reset, ACCEPT_WAIT_MS)
			return () => clearTimeout(timer)
		}
		// Stopped from elsewhere (the user, or a failed start).
		if (viewState === 'IDLE' && !ticket && !pendingTarget)
			running.current = null
	}, [viewState, ticket, pendingTarget, peerProgress])
}
