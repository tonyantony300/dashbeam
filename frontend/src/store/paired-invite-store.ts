import { create } from 'zustand'
import type { PairedInvitePayload } from '@/lib/pairing-api'

type PairedInviteState = {
	invite: PairedInvitePayload | null
	/** The sheet was closed without answering; the offer stays pending and Receive lists it. */
	dismissed: boolean
	/** Who the offer just accepted came from, for "Received from" on completion. */
	lastSender: string | null
	setLastSender: (name: string | null) => void
	/** A new (or cleared) invite always starts un-dismissed so it pops up. */
	setInvite: (invite: PairedInvitePayload | null) => void
	setDismissed: (dismissed: boolean) => void
}

export const usePairedInviteStore = create<PairedInviteState>((set) => ({
	invite: null,
	dismissed: false,
	lastSender: null,
	setLastSender: (lastSender) => set({ lastSender }),
	setInvite: (invite) => set({ invite, dismissed: false }),
	setDismissed: (dismissed) => set({ dismissed }),
}))
