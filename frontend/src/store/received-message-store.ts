import { create } from 'zustand'

export interface ReceivedMessage {
	id: number
	text: string
	/** Null when the message came from a pasted ticket, which names no one. */
	senderName: string | null
	endpointId: string | null
}

interface ReceivedMessageStore {
	/** Oldest first; the dialog shows the head. Held in memory only. */
	queue: ReceivedMessage[]
	push: (message: Omit<ReceivedMessage, 'id'>) => void
	/** Drops the message on screen and brings up the next one, if any. */
	dismiss: () => void
}

let nextId = 1

export const useReceivedMessageStore = create<ReceivedMessageStore>()(
	(set) => ({
		queue: [],
		push: (message) =>
			set((state) => ({
				queue: [...state.queue, { ...message, id: nextId++ }],
			})),
		dismiss: () => set((state) => ({ queue: state.queue.slice(1) })),
	})
)
