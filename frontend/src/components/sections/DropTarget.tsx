import { UploadSimpleIcon } from '@phosphor-icons/react'
import { type DOMAttributes, useState } from 'react'
import { Button } from '@/components/ui/button'
import { useTranslation } from '@/i18n'
import { cn } from '@/lib/utils'

/** Where files and folders go in. Drag-and-drop on desktop; buttons work everywhere. */
export function DropTarget({
	compact,
	onFiles,
	onFolder,
	onPhotos,
	dragProps,
	dragging,
}: {
	compact?: boolean
	onFiles?: () => void
	onFolder?: () => void
	/** Adds a Photos button (mobile photo picker). */
	onPhotos?: () => void
	/** Drag-and-drop handlers (e.g. useDragDrop's dropzoneDragProps). */
	dragProps?: DOMAttributes<HTMLElement>
	/** Force the drag-over look when the caller tracks dragging itself. */
	dragging?: boolean
}) {
	const { t } = useTranslation()
	const [over, setOver] = useState(false)
	const active = dragging ?? over
	const size = compact ? 'sm' : 'lg'
	return (
		<section
			{...dragProps}
			data-dragging={active || undefined}
			onDragEnter={(e) => {
				setOver(true)
				dragProps?.onDragEnter?.(e)
			}}
			onDragLeave={(e) => {
				// Moving onto a child fires leave on the section; ignore that.
				if (!e.currentTarget.contains(e.relatedTarget as Node | null))
					setOver(false)
				dragProps?.onDragLeave?.(e)
			}}
			onDrop={(e) => {
				setOver(false)
				dragProps?.onDrop?.(e)
			}}
			className={cn(
				'flex flex-col items-center justify-center rounded-3xl border-2 border-dashed border-input bg-muted/30 px-4 text-center transition-colors focus-within:border-ring',
				'data-dragging:border-primary data-dragging:bg-muted',
				compact ? 'gap-3 py-5' : 'gap-4 py-12'
			)}
		>
			<span
				aria-hidden="true"
				className={cn(
					'grid place-items-center bg-muted text-foreground',
					compact ? 'size-10 rounded-xl' : 'size-14 rounded-2xl'
				)}
			>
				<UploadSimpleIcon className={compact ? 'size-5' : 'size-7'} />
			</span>
			<p
				className={cn(
					'text-balance',
					compact ? 'text-muted-foreground text-sm' : 'font-medium text-base'
				)}
			>
				{active ? (
					t('common:drop.dropHere')
				) : (
					<>
						<span className="hidden @3xl:inline">
							{t('common:drop.prompt')}
						</span>
						<span className="@3xl:hidden">{t('common:drop.promptTouch')}</span>
					</>
				)}
			</p>
			<div className="flex flex-wrap justify-center gap-2">
				<Button
					size={size}
					variant={compact ? 'secondary' : 'default'}
					onClick={onFiles}
				>
					{t('common:drop.files')}
				</Button>
				<Button size={size} variant="secondary" onClick={onFolder}>
					{t('common:drop.folder')}
				</Button>
				{onPhotos && (
					<Button size={size} variant="secondary" onClick={onPhotos}>
						{t('common:drop.photos')}
					</Button>
				)}
			</div>
		</section>
	)
}
