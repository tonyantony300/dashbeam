import { Square } from 'lucide-react'
import { useTranslation } from '../../i18n/react-i18next-compat'
import { useSenderStore } from '../../store/sender-store'
import { StatusIndicator } from '../common/StatusIndicator'
import { Button } from '../ui/button'
import { Tooltip, TooltipContent, TooltipTrigger } from '../ui/tooltip'

interface SharingActiveHeaderProps {
	selectedPaths: string[]
	selectedPath: string | null
	statusText: string
	isCompleted: boolean
	isTransporting: boolean
	activeConnectionCount: number
	isBroadcastMode: boolean
	onStopSharing: () => Promise<void>
}

export function SharingActiveHeader({
	selectedPaths,
	selectedPath,
	statusText,
	isCompleted,
	isTransporting,
	activeConnectionCount,
	isBroadcastMode,
	onStopSharing,
}: SharingActiveHeaderProps) {
	const { t } = useTranslation()
	const textItems = useSenderStore((state) => state.textItems)
	// Typed text is named by what it is, not by its staged `.txt` file.
	const nameOf = (path: string | null | undefined) =>
		path && path in textItems
			? t('common:sender.text.itemLabel')
			: path?.split('/').pop() || ''

	return (
		<div className="flex w-full items-start justify-between gap-3">
			<div className="min-w-0">
				<Tooltip disabled={!selectedPath && selectedPaths.length <= 1}>
					<TooltipTrigger>
						<p className="text-xs mb-2 max-w-40 sm:max-w-96 truncate text-left">
							<strong className="mr-1">{t('common:sender.fileLabel')}</strong>{' '}
							{selectedPaths.length > 1
								? t('common:sender.multipleFilesSelected', {
										name: nameOf(selectedPaths[0]),
										count: selectedPaths.length - 1,
									})
								: nameOf(selectedPath)}
						</p>
					</TooltipTrigger>
					<TooltipContent className="max-w-xs" side="inline-end">
						<ul className="list-disc pl-4 text-left max-h-60 overflow-auto">
							{selectedPaths.map((path) => (
								<li key={path} className="text-xs">
									{nameOf(path)}
								</li>
							))}
						</ul>
					</TooltipContent>
				</Tooltip>

				<StatusIndicator
					isCompleted={isCompleted}
					isTransporting={isTransporting}
					statusText={statusText}
					activeConnectionCount={activeConnectionCount}
					isBroadcastMode={isBroadcastMode}
				/>
			</div>

			<Button
				size="icon-lg"
				type="button"
				onClick={onStopSharing}
				variant="destructive-outline"
				className="shrink-0 rounded-full font-medium transition-colors not-disabled:not-active:not-data-pressed:before:shadow-none dark:not-disabled:before:shadow-none dark:not-disabled:not-active:not-data-pressed:before:shadow-none"
				aria-label={t('common:sender.stopSharing')}
			>
				<Square className="w-4 h-4" fill="currentColor" />
			</Button>
		</div>
	)
}
