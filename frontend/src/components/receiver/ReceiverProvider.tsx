import { createContext, useContext } from 'react'
import { useKeepScreenOn } from '@/hooks/use-keep-screen-on'
import { useReceiver, type UseReceiverReturn } from '@/hooks/useReceiver'

const ReceiverContext = createContext<UseReceiverReturn | null>(null)

/** Keeps receive handlers alive across routes (e.g. settings) so paired invites can be accepted globally. */
export function ReceiverProvider({ children }: { children: React.ReactNode }) {
	const receiver = useReceiver()
	// Held here, not in the receive card: the download carries on if the user
	// opens settings, and a locked phone would stall it. On Android the files
	// are still being copied out after `isCompleted`, until the export ends.
	useKeepScreenOn(
		receiver.isReceiving && (!receiver.isCompleted || receiver.isExportPending)
	)
	return (
		<ReceiverContext.Provider value={receiver}>
			{children}
		</ReceiverContext.Provider>
	)
}

export function useReceiverContext(): UseReceiverReturn {
	const context = useContext(ReceiverContext)
	if (!context) {
		throw new Error('useReceiverContext must be used within ReceiverProvider')
	}
	return context
}
