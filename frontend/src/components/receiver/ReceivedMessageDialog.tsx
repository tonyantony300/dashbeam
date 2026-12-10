import { Check, Copy, Download, MessageSquare } from 'lucide-react'
import { useEffect, useMemo, useRef, useState } from 'react'
import { useLocation } from 'react-router-dom'
import { useTranslation } from '@/i18n'
import { deviceTypeIcon } from '@/lib/device-icon'
import { handleExternalLinkClick } from '@/lib/openExternalUrl'
import { formatOsLabel } from '@/lib/pairing-api'
import { IS_IOS, IS_WEB } from '@/lib/platform'
import { downloadDir, invoke, joinPath, saveDialog } from '@/lib/platform-api'
import { linkifyText, textItemFileName } from '@/lib/text-item'
import { copyTextToClipboard } from '@/lib/utils'
import { usePairingDataStore } from '@/store/pairing-data-store'
import {
	type ReceivedMessage,
	useReceivedMessageStore,
} from '@/store/received-message-store'
import { Badge } from '../ui/badge'
import { Button } from '../ui/button'
import {
	Dialog,
	DialogDescription,
	DialogPopup,
	DialogTitle,
} from '../ui/dialog'
import { toastManager } from '../ui/toast'

/**
 * Shows a received text message: who sent it, the text, and Copy. Mounted once
 * at the root so a message appears whatever screen the user is on — a trusted
 * device's message arrives with nobody on the Receive tab. A full-screen page
 * on phones, a modal elsewhere.
 */
export function ReceivedMessageDialog() {
	const { pathname } = useLocation()
	// The Receive page lists messages inline.
	const onReceivePage = pathname === '/receive'
	const queued = useReceivedMessageStore((state) => state.queue[0] ?? null)
	const message = onReceivePage ? null : queued
	const waiting = useReceivedMessageStore((state) =>
		Math.max(state.queue.length - 1, 0)
	)
	const dismiss = useReceivedMessageStore((state) => state.dismiss)
	// Kept so the popup still has its content while it fades out.
	const lastMessage = useRef(message)
	if (message) lastMessage.current = message
	const shown = message ?? lastMessage.current

	return (
		<Dialog
			open={message != null}
			onOpenChange={(open) => {
				if (!open) dismiss()
			}}
		>
			<DialogPopup
				showCloseButton={false}
				bottomStickOnMobile={false}
				viewportClassName="max-sm:grid-rows-[1fr] max-sm:p-0"
				className="max-sm:row-start-1 max-sm:h-full max-sm:max-w-none max-sm:rounded-none max-sm:border-0 max-sm:before:hidden"
			>
				{shown && (
					<MessageBody
						// A fresh body per message resets "Copied" and the scroll.
						key={shown.id}
						message={shown}
						waiting={waiting}
						onClose={dismiss}
					/>
				)}
			</DialogPopup>
		</Dialog>
	)
}

function MessageBody({
	message,
	waiting,
	onClose,
}: {
	message: ReceivedMessage
	waiting: number
	onClose: () => void
}) {
	const { t } = useTranslation()
	const [copied, setCopied] = useState(false)
	const copiedTimer = useRef<number | undefined>(undefined)
	useEffect(() => () => window.clearTimeout(copiedTimer.current), [])

	const device = usePairingDataStore((state) =>
		message.endpointId
			? state.devices.find(
					(d) =>
						d.endpoint_id.toLowerCase() === message.endpointId?.toLowerCase()
				)
			: undefined
	)
	// The name this device knows the sender by wins over the one it announced.
	const senderName = device?.display_name || message.senderName
	const osLabel = formatOsLabel(device?.os)
	const SenderIcon = device ? deviceTypeIcon(device.device_type) : MessageSquare
	const segments = useMemo(() => linkifyText(message.text), [message.text])

	const copy = async () => {
		try {
			await copyTextToClipboard(message.text)
			setCopied(true)
			window.clearTimeout(copiedTimer.current)
			copiedTimer.current = window.setTimeout(() => setCopied(false), 2000)
		} catch (error) {
			console.error('Failed to copy message:', error)
			toastManager.add({
				title: t('common:errors.copyFailed'),
				type: 'error',
			})
		}
	}

	const save = () => saveMessageText(message.text, t)

	return (
		<div className="flex min-h-0 flex-1 flex-col max-sm:pt-(--safe-area-top)">
			<div className="flex shrink-0 flex-col items-center gap-3 px-6 pt-10 pb-5 text-center sm:flex-row sm:pt-6 sm:pb-4 sm:text-start">
				<span
					aria-hidden="true"
					className="flex size-16 shrink-0 items-center justify-center rounded-full bg-accent text-accent-foreground sm:size-11"
				>
					<SenderIcon className="size-8 sm:size-5" />
				</span>
				<div className="min-w-0 max-w-full sm:flex-1">
					<DialogTitle className="truncate text-2xl leading-normal sm:text-lg">
						{senderName ?? t('common:receiver.message.titleUnknown')}
					</DialogTitle>
					{senderName ? (
						<DialogDescription>
							{t('common:receiver.message.sentYou')}
						</DialogDescription>
					) : null}
				</div>
				{osLabel ? (
					<Badge variant="secondary" className="shrink-0">
						{osLabel}
					</Badge>
				) : null}
			</div>

			<div className="flex min-h-0 flex-1 flex-col px-4 sm:px-6">
				<div
					dir="auto"
					className="wrap-anywhere min-h-24 flex-1 select-text overflow-y-auto overscroll-contain whitespace-pre-wrap rounded-lg border bg-muted/40 p-4 text-start text-base sm:max-h-[50dvh] sm:text-sm"
				>
					{segments.map((segment, index) =>
						segment.type === 'link' ? (
							<a
								// biome-ignore lint/suspicious/noArrayIndexKey: segments never reorder
								key={index}
								href={segment.value}
								target="_blank"
								rel="noopener noreferrer"
								className="text-info-foreground underline underline-offset-2"
								onClick={(event) =>
									handleExternalLinkClick(event, segment.value)
								}
							>
								{segment.value}
							</a>
						) : (
							segment.value
						)
					)}
				</div>
			</div>

			<div className="flex shrink-0 flex-col gap-2 px-4 pt-4 pb-[calc(--spacing(4)+var(--safe-area-bottom))] sm:flex-row-reverse sm:justify-start sm:px-6 sm:pb-6">
				<Button type="button" onClick={() => void copy()}>
					{copied ? <Check /> : <Copy />}
					{copied
						? t('common:receiver.message.copied')
						: t('common:receiver.message.copy')}
				</Button>
				<Button type="button" variant="outline" onClick={() => void save()}>
					<Download />
					{t('common:receiver.message.save')}
				</Button>
				<Button type="button" variant="ghost" onClick={onClose}>
					{waiting > 0
						? t('common:receiver.message.next', { count: waiting })
						: t('common:receiver.message.close')}
				</Button>
			</div>
		</div>
	)
}

/** Saves a received message as a .txt file (save dialog; Documents on iOS). */
export async function saveMessageText(
	text: string,
	t: (key: string) => string
): Promise<void> {
		const fileName = textItemFileName(text)
		try {
			if (IS_WEB) {
				const url = URL.createObjectURL(
					new Blob([text], { type: 'text/plain;charset=utf-8' })
				)
				const link = document.createElement('a')
				link.href = url
				link.download = fileName
				link.click()
				URL.revokeObjectURL(url)
				return
			}
			// iOS has no save-as picker; Documents is what the Files app shows.
			const destPath = IS_IOS
				? await joinPath(await downloadDir(), fileName)
				: await saveDialog({
						defaultPath: fileName,
						filters: [{ name: 'Text', extensions: ['txt'] }],
					})
			if (!destPath) return
			await invoke('save_text_file', { destPath, contents: text })
			toastManager.add({
				title: t('common:receiver.message.saved'),
				type: 'success',
			})
		} catch (error) {
			console.error('Failed to save message:', error)
			toastManager.add({
				title: t('common:receiver.message.saveFailed'),
				description: String(error),
				type: 'error',
			})
		}
	}
