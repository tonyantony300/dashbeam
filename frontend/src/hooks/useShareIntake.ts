import { useEffect, useRef } from 'react'
import { useLocation, useNavigate } from 'react-router-dom'
import { useSenderContext } from '@/components/sender/SenderProvider'
import { useTranslation } from '@/i18n'
import { createShareIntake } from '@/lib/share-intake'
import { consumeShareIntent, onShareReceived } from '@/plugins/nativeUtils'
import { useCopyProgressStore } from '@/store/copy-progress-store'
import { useSenderStore } from '@/store/sender-store'

/**
 * App-lifetime share-sheet intake (Android and iOS only; RootLayout mounts it).
 * Shares are consumed while the sender is idle, whatever screen is open.
 */
export function useShareIntake(): void {
	const { handleFilesSelect } = useSenderContext()
	const navigate = useNavigate()
	const { pathname } = useLocation()
	const { t } = useTranslation()
	// Read through a ref so the platform listeners are set up once, not per render.
	const latest = useRef({ handleFilesSelect, navigate, pathname, t })
	latest.current = { handleFilesSelect, navigate, pathname, t }

	useEffect(() => {
		const goToSend = () => {
			const { navigate, pathname } = latest.current
			if (pathname !== '/') navigate('/')
		}

		const intake = createShareIntake({
			isSenderIdle: () => useSenderStore.getState().viewState === 'IDLE',
			isCopying: () => useCopyProgressStore.getState().isCopying,
			startShare: (handlers, onTarget) =>
				consumeShareIntent(
					handlers.onStart,
					handlers.onEvent,
					handlers.onComplete,
					handlers.onError,
					onTarget
				),
			ui: useCopyProgressStore.getState(),
			// A share replaces the leftover selection instead of joining it.
			applyPaths: (paths) =>
				latest.current.handleFilesSelect(paths, 'file', { replace: true }),
			setPendingTarget: (endpointId) =>
				useSenderStore.getState().setPendingSendTarget(endpointId),
			showSendScreen: goToSend,
			reportError: (message) => {
				const { t } = latest.current
				useSenderStore
					.getState()
					.showAlert(
						t('common:errors.fileDialogFailed'),
						`${t('common:errors.fileDialogFailedDesc')}: ${message}`,
						'error'
					)
			},
		})

		let disposed = false
		let unlisten: (() => void) | undefined
		void onShareReceived(() => {
			goToSend()
			void intake.drain()
		}).then((stop) => {
			if (disposed) stop()
			else unlisten = stop
		})

		void intake.drain()
		// A share that arrived while the sender or a copy was busy waits for it to free up.
		const unsubSender = useSenderStore.subscribe((s, prev) => {
			if (s.viewState === 'IDLE' && prev.viewState !== 'IDLE')
				void intake.drain()
		})
		const unsubCopy = useCopyProgressStore.subscribe((s, prev) => {
			if (prev.isCopying && !s.isCopying) void intake.drain()
		})

		return () => {
			disposed = true
			unlisten?.()
			unsubSender()
			unsubCopy()
		}
	}, [])
}
