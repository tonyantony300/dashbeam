import { Pencil, X } from 'lucide-react'
import { memo } from 'react'
import { getPreviewFileIcon } from '@/lib/fileIcons'
import { getPathBaseName } from '@/lib/selection-summary'
import { textSnippet } from '@/lib/text-item'
import { formatFileSize } from '@/lib/utils'
import { useTranslation } from '../../i18n/react-i18next-compat'
import { Button } from '../ui/button'

interface SelectionFileRowProps {
	path: string
	mimeType: string | undefined
	size: number | null | undefined
	/** Set when the row is typed text, shown by its content instead of a name. */
	text?: string
	/** Keep stable, or every row re-renders on each change. */
	onRemove: (path: string, button: HTMLElement) => void
	/** Keep stable too. Only used by text rows. */
	onEdit?: (path: string) => void
}

export const SelectionFileRow = memo(function SelectionFileRow({
	path,
	mimeType,
	size,
	text,
	onRemove,
	onEdit,
}: SelectionFileRowProps) {
	const { t } = useTranslation()
	const fileName = getPathBaseName(path)
	const isText = text !== undefined
	const name = isText ? t('common:sender.text.itemLabel') : fileName

	return (
		<li className="flex items-center gap-3 rounded-lg px-2 py-1 [contain-intrinsic-size:auto_3rem] [content-visibility:auto] hover:bg-accent">
			<div
				aria-hidden="true"
				className="flex size-10 shrink-0 items-center justify-center *:shrink-0 *:scale-75"
			>
				<div>{getPreviewFileIcon(mimeType, fileName)}</div>
			</div>
			{isText ? (
				<span className="min-w-0 flex-1 text-start">
					<span className="block text-muted-foreground text-xs">{name}</span>
					<span className="line-clamp-2 wrap-anywhere text-sm" dir="auto">
						{textSnippet(text)}
					</span>
				</span>
			) : (
				<span
					className="line-clamp-2 min-w-0 flex-1 break-all text-sm"
					title={path}
				>
					{name}
				</span>
			)}
			<span className="shrink-0 text-muted-foreground text-xs tabular-nums">
				{size === undefined ? '…' : size === null ? '-' : formatFileSize(size)}
			</span>
			{isText && onEdit && (
				<Button
					type="button"
					variant="ghost"
					size="icon"
					className="text-muted-foreground"
					aria-label={t('common:sender.text.editTitle')}
					onClick={() => onEdit(path)}
				>
					<Pencil />
				</Button>
			)}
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
