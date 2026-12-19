import { CheckCircle, ExternalLinkIcon, XCircle } from 'lucide-react'
import { useTranslation } from '../../i18n/react-i18next-compat'
import { handleExternalLinkClick } from '../../lib/openExternalUrl'
import { IS_IOS, IS_STORE_BUILD, IS_WEB } from '../../lib/platform'
import { formatReceiveSavePath } from '../../lib/receive-save-path'
import { calculateAverageSpeed } from '../../lib/support-prompt'
import { DONATE_LINK } from '../../lib/version'
import { formatFileSize } from '../../lib/utils'
import { useSupportPromptStore } from '../../store/support-prompt-store'
import type { SuccessScreenProps } from '../../types/transfer'
import { Button } from '../ui/button'
import { Spinner } from '../ui/spinner'

function formatDuration(ms: number): string {
	if (ms === 0) {
		return 'NA'
	} else if (ms < 1000) {
		return `${ms}ms`
	} else if (ms < 60000) {
		return `${(ms / 1000).toFixed(1)}s`
	} else {
		const minutes = Math.floor(ms / 60000)
		const seconds = ((ms % 60000) / 1000).toFixed(1)
		return `${minutes}m ${seconds}s`
	}
}

function formatSpeed(bytesPerSecond: number): string {
	if (bytesPerSecond === 0) return 'NA'

	const mbps = bytesPerSecond / (1024 * 1024)
	const kbps = bytesPerSecond / 1024

	if (mbps >= 1) {
		return `${mbps.toFixed(2)} MB/s`
	} else {
		return `${kbps.toFixed(2)} KB/s`
	}
}

export function TransferSuccessScreen({
	metadata,
	onDone,
	onOpenFolder,
	isOpenPending = false,
}: SuccessScreenProps) {
	const wasStopped = metadata.wasStopped || false
	const isDirectory = metadata.pathType === 'directory'
	const isMessage = metadata.isMessage === true
	const { t } = useTranslation()
	const donateLinkText = t('common:transfer.donateLink')
	const [donatePromptBefore, donatePromptAfter = ''] = t(
		'common:transfer.donatePrompt'
	).split('{{link}}')

	// Read metadata before onDone clears it.
	const handleDone = () => {
		useSupportPromptStore.getState().maybeOpen(metadata)
		onDone()
	}

	return (
		<div className="flex flex-col items-center justify-center space-y-6 ">
			<div className="flex items-center justify-center">
				{wasStopped ? (
					<XCircle size={44} className="text-destructive" />
				) : (
					<CheckCircle size={44} className="text-success" />
				)}
			</div>

			<div className="text-center">
				<h2 className="text-2xl font-semibold mb-2">
					{wasStopped
						? t('common:transfer.stopped')
						: isMessage
							? t('common:transfer.messageDelivered')
							: t('common:transfer.complete')}
				</h2>
				<p className="text-sm text-muted-foreground">
					{wasStopped
						? t('common:transfer.wasStopped')
						: isMessage
							? t('common:transfer.messageDeliveredDesc')
							: t('common:transfer.successMessage')}
				</p>
			</div>

			<div className="bg-opacity-10 rounded-lg p-4 w-full max-w-full">
				<div className="space-y-2">
					{/* A message's file name is just its first line — not worth a row. */}
					<div
						className={`flex justify-between items-center ${isMessage ? 'hidden' : ''}`}
					>
						<span className="text-sm font-medium mr-2">
							{metadata.itemCount && metadata.itemCount > 1
								? t('common:transfer.files')
								: isDirectory
									? t('common:transfer.folder')
									: t('common:transfer.file')}
							:
						</span>
						<span
							className="text-sm truncate max-w-full"
							title={metadata.fileName}
						>
							{metadata.itemCount && metadata.itemCount > 1
								? t('common:transfer.multipleFiles', {
										count: metadata.itemCount,
									})
								: metadata.fileName}
						</span>
					</div>

					{metadata.downloadPath && (
						<div className="flex justify-between items-center">
							<span className="text-sm font-medium mr-2">
								{t('common:transfer.downloadPath')}:
							</span>
							<span
								className="text-sm truncate max-w-full"
								title={metadata.downloadPath}
							>
								{IS_IOS
									? formatReceiveSavePath(metadata.downloadPath)
									: metadata.downloadPath}
							</span>
						</div>
					)}

					<div className="flex justify-between items-center">
						<span className="text-sm font-medium mr-2">
							{isDirectory
								? t('common:transfer.folderSize')
								: t('common:transfer.fileSize')}
							:
						</span>
						<span className="text-sm">
							{wasStopped
								? 'NA'
								: formatFileSize(metadata.fileSize, {
										zeroValue: 'NA',
										precision: 1,
										smallPrecision: 1,
									})}
						</span>
					</div>

					<div className="flex justify-between items-center">
						<span className="text-sm font-medium mr-2">
							{t('common:transfer.duration')}:
						</span>
						<span className="text-sm">
							{wasStopped ? 'NA' : formatDuration(metadata.duration)}
						</span>
					</div>

					<div className="flex justify-between items-center">
						<span className="text-sm font-medium mr-2">
							{t('common:transfer.avgSpeed')}:
						</span>
						<span className="text-sm">
							{wasStopped
								? 'NA'
								: formatSpeed(
										calculateAverageSpeed(metadata.fileSize, metadata.duration)
									)}
						</span>
					</div>
				</div>
			</div>

			{onOpenFolder && !IS_WEB ? (
				<div className="flex gap-3 w-full max-w-sm">
					{/* Rendered from the first frame, disabled until the files land —
					    a button that appears late reads as broken. */}
					<Button
						type="button"
						variant="secondary"
						onClick={onOpenFolder}
						disabled={isOpenPending}
						className="flex-1"
					>
						{isOpenPending ? (
							<Spinner className="size-3" />
						) : (
							<ExternalLinkIcon size={12} />
						)}
						{t('common:transfer.open')}
					</Button>
					<Button type="button" className="flex-1" onClick={handleDone}>
						{t('common:transfer.done')}
					</Button>
				</div>
			) : (
				<Button type="button" className="w-full" onClick={handleDone}>
					{t('common:transfer.done')}
				</Button>
			)}

			{!wasStopped && !IS_STORE_BUILD ? (
				<p className="text-center text-xs sm:text-sm text-muted-foreground">
					{donatePromptBefore}
					<a
						href={DONATE_LINK}
						onClick={(event) => handleExternalLinkClick(event, DONATE_LINK)}
						target="_blank"
						rel="noopener noreferrer"
						className="font-medium text-foreground/70 underline decoration-muted-foreground/40 underline-offset-4 transition-colors hover:text-primary hover:decoration-primary/60"
					>
						{donateLinkText}
					</a>
					{donatePromptAfter}
				</p>
			) : null}
		</div>
	)
}
