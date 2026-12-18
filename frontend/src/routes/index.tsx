import { useEffect } from 'react'
import { useLocation, useNavigate } from 'react-router-dom'
import { ReceivePage } from '@/components/receive/ReceivePage'
import { useReceiverContext } from '@/components/receiver/ReceiverProvider'
import { SendPage } from '@/components/send/SendPage'
import { toastManager } from '@/components/ui/toast'
import { useTranslation } from '@/i18n'
import { invoke, listen, listenForReceiveLinks } from '@/lib/platform-api'
import { ticketFromReceiveLink } from '@/lib/receive-link'
import { relayFallbackToastDescriptionKey } from '@/lib/relay-fallback-toast'
import { cn } from '@/lib/utils'
import { useSenderStore } from '@/store/sender-store'
import { useTransferTabStore } from '@/store/transfer-tab-store'

export function IndexPage() {
	const { pathname } = useLocation()
	const navigate = useNavigate()
	const activeTab: 'send' | 'receive' = pathname.startsWith('/receive')
		? 'receive'
		: 'send'
	const { t } = useTranslation()
	const { handleTicketChange } = useReceiverContext()

	// Store actions
	const setSelectedPath = useSenderStore((state) => state.setSelectedPath)
	const setPathType = useSenderStore((state) => state.setPathType)
	const requestedTab = useTransferTabStore((state) => state.requestedTab)
	const clearRequestedTab = useTransferTabStore(
		(state) => state.clearRequestedTab
	)

	useEffect(() => {
		const applyReceiveLink = (url: string) => {
			const ticket = ticketFromReceiveLink(url)
			if (!ticket) return
			handleTicketChange(ticket)
			navigate('/receive')
		}

		const unlisten = listenForReceiveLinks(applyReceiveLink)
		return () => {
			void unlisten.then((stop) => stop())
		}
	}, [handleTicketChange, navigate])

	useEffect(() => {
		if (requestedTab) {
			navigate(requestedTab === 'receive' ? '/receive' : '/')
			clearRequestedTab()
		}
	}, [requestedTab, clearRequestedTab, navigate])

	useEffect(() => {
		const applyIntent = async (path: string) => {
			navigate('/')
			setSelectedPath(path)
			try {
				const type = await invoke<string>('check_path_type', { path })
				setPathType(type as 'file' | 'directory')
			} catch {
				setPathType(null)
			}
		}

		invoke<string | null>('check_launch_intent')
			.then((path) => {
				if (path) applyIntent(path)
			})
			.catch((e) => console.error('Failed to check launch intent:', e))

		const unlistenPromise = listen<string>('launch-intent', (event) => {
			if (event.payload) applyIntent(event.payload)
		})

		// Surface the custom->public relay fallback at transfer time so a user who
		// chose "custom for privacy" is not silently put on public relays.
		const unlistenFellBackPromise = listen<string>(
			'relay-fell-back',
			(event) => {
				const descriptionKey = relayFallbackToastDescriptionKey(event.payload)
				if (!descriptionKey) {
					return
				}

				toastManager.add({
					title: t('footer.relay.fellBackToastTitle'),
					description: t(descriptionKey),
					type: 'warning',
				})
			}
		)

		return () => {
			unlistenPromise.then((unlisten) => unlisten())
			unlistenFellBackPromise.then((unlisten) => unlisten())
		}
	}, [setSelectedPath, setPathType, t, navigate])

	// Both pages stay mounted so a running send or receive keeps its listeners.
	return (
		<div className="flex min-h-0 min-w-0 flex-1">
			<div
				className={cn(
					'flex min-h-0 min-w-0 flex-1',
					activeTab !== 'send' && 'hidden'
				)}
			>
				<SendPage visible={activeTab === 'send'} />
			</div>
			<div
				className={cn(
					'flex min-h-0 min-w-0 flex-1',
					activeTab !== 'receive' && 'hidden'
				)}
			>
				<ReceivePage visible={activeTab === 'receive'} />
			</div>
		</div>
	)
}
