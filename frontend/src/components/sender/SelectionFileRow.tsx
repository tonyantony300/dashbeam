import { X } from 'lucide-react'
import { memo } from 'react'
import { getPreviewFileIcon } from '@/lib/fileIcons'
import { getPathBaseName } from '@/lib/selection-summary'
import { formatFileSize } from '@/lib/utils'
import { useTranslation } from '../../i18n/react-i18next-compat'
import { Button } from '../ui/button'

interface SelectionFileRowProps {
	path: string
	mimeType: string | undefined
	size: number | null | undefined
	/** Keep stable, or every row re-renders on each change. */
	onRemove: (path: string, button: HTMLElement) => void
}

export const SelectionFileRow = memo(function SelectionFileRow({
	path,
	mimeType,
	size,
	onRemove,
}: SelectionFileRowProps) {
	const { t } = useTranslation()
	const name = getPathBaseName(path)

	return (
		<li className="flex items-center gap-3 rounded-lg px-2 py-1 [contain-intrinsic-size:auto_3rem] [content-visibility:auto] hover:bg-accent">
			<div
				aria-hidden="true"
				className="flex size-10 shrink-0 items-center justify-center *:shrink-0 *:scale-75"
			>
				<div>{getPreviewFileIcon(mimeType, name)}</div>
			</div>
			<span
				className="line-clamp-2 min-w-0 flex-1 break-all text-sm"
				title={path}
			>
				{name}
			</span>
			<span className="shrink-0 text-muted-foreground text-xs tabular-nums">
				{size === undefined ? '…' : size === null ? '—' : formatFileSize(size)}
			</span>
			<Button
				type="button"
				variant="ghost"
				size="icon"
				className="text-muted-foreground"
				aria-label={t('common:sender.removeItem', { name })}
				data-remove-file=""
				onClick={(event) => onRemove(path, event.currentTarget)}
			>
				<X />
			</Button>
		</li>
	)
})
