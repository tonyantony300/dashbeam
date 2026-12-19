/**
 * Outcome of asking the receiver to accept a paired invite.
 *
 * - `accepted`: local acceptance began and the transfer was launched.
 * - `busy`: the receiver refused because another transfer is active; the
 *   invite can be retried later.
 * - `failed`: acceptance could not be started.
 */
export type AcceptPairedInviteResult = 'accepted' | 'busy' | 'failed'

/**
 * Runs one local acceptance attempt and tells the sender "accepted" only when
 * local acceptance actually began.
 *
 * The acknowledgement is fired from the start callback (after `onAccepted`),
 * not before the receiver has admitted the invite. It is best-effort: a
 * failed notification must not turn the local outcome into a failure. Any
 * refusal, failure, or acceptance that never invokes its start callback skips
 * both the UI update and the acknowledgement.
 */
export async function acceptInviteAndAcknowledge({
	accept,
	onAccepted,
	acknowledge,
}: {
	accept: (onAccepted: () => void) => Promise<AcceptPairedInviteResult>
	onAccepted?: () => void
	acknowledge: () => Promise<void>
}): Promise<AcceptPairedInviteResult> {
	let started = false
	let acknowledgement: Promise<void> | null = null
	let result: AcceptPairedInviteResult
	try {
		result = await accept(() => {
			if (started) return
			started = true
			onAccepted?.()
			try {
				acknowledgement = Promise.resolve(acknowledge()).catch(() => {
					// Best-effort notify; the local transfer proceeds regardless.
				})
			} catch {
				// A synchronous throw from a best-effort notification is ignored.
			}
		})
	} catch {
		if (acknowledgement) await acknowledgement
		return 'failed'
	}
	if (acknowledgement) await acknowledgement
	if (result !== 'accepted' || !started) {
		return result === 'accepted' ? 'failed' : result
	}
	return 'accepted'
}
