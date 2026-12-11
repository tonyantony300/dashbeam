import { create } from 'zustand'
import {
	parseSupportPromptState,
	type SupportPromptState,
	shouldShowSupportPrompt,
} from '@/lib/support-prompt'
import { usePairedInviteStore } from '@/store/paired-invite-store'
import type { TransferMetadata } from '@/types/transfer'

const STORAGE_KEY = 'dashbeam.support-prompt'

function load(): SupportPromptState {
	try {
		return parseSupportPromptState(
			typeof localStorage === 'undefined'
				? null
				: localStorage.getItem(STORAGE_KEY)
		)
	} catch {
		return parseSupportPromptState(null)
	}
}

function save(state: SupportPromptState): void {
	try {
		if (typeof localStorage !== 'undefined') {
			localStorage.setItem(STORAGE_KEY, JSON.stringify(state))
		}
	} catch {
		// Losing the counters only means the prompt may show a little early.
	}
}

type SupportPromptStore = {
	/** The transfer that triggered the prompt; null while closed. */
	transfer: TransferMetadata | null
	persisted: SupportPromptState
	recordCompletion: () => void
	/** Called when Done dismisses a success screen. */
	maybeOpen: (transfer: TransferMetadata) => void
	close: () => void
	markDonateClicked: () => void
	optOut: () => void
}

export const useSupportPromptStore = create<SupportPromptStore>((set, get) => {
	const update = (patch: Partial<SupportPromptState>) => {
		const persisted = { ...get().persisted, ...patch }
		save(persisted)
		set({ persisted })
	}

	return {
		transfer: null,
		persisted: load(),
		recordCompletion: () =>
			update({ completedCount: get().persisted.completedCount + 1 }),
		maybeOpen: (transfer) => {
			const { persisted } = get()
			if (usePairedInviteStore.getState().invite !== null) return
			const now = Date.now()
			if (!shouldShowSupportPrompt(persisted, transfer, now)) return
			update({
				lastShownAt: now,
				completedAtLastShown: persisted.completedCount,
			})
			set({ transfer })
		},
		close: () => set({ transfer: null }),
		markDonateClicked: () => {
			update({ donateClickedAt: Date.now() })
			set({ transfer: null })
		},
		optOut: () => {
			update({ optedOut: true })
			set({ transfer: null })
		},
	}
})
