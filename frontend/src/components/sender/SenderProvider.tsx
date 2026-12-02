import { createContext, useContext } from 'react'
import { useOutboxRunner } from '@/hooks/useOutboxRunner'
import { type UseSenderReturn, useSender } from '@/hooks/useSender'

const SenderContext = createContext<UseSenderReturn | null>(null)

/** Keeps the share lifecycle alive across routes (e.g. settings) so completions and progress are not dropped. */
export function SenderProvider({ children }: { children: React.ReactNode }) {
	const sender = useSender()
	useOutboxRunner(sender)
	return (
		<SenderContext.Provider value={sender}>{children}</SenderContext.Provider>
	)
}

export function useSenderContext(): UseSenderReturn {
	const context = useContext(SenderContext)
	if (!context) {
		throw new Error('useSenderContext must be used within SenderProvider')
	}
	return context
}
