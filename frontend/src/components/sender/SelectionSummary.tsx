import {
	ChevronRight,
	FilePlus,
	FolderPlus,
	Pencil,
	Plus,
	Type,
} from 'lucide-react'
import { Fragment, useRef, useState } from 'react'
import { useSelectionDetails } from '@/hooks/useSelectionDetails'
import { getPreviewFileIcon } from '@/lib/fileIcons'
import {
	getPathBaseName,
	groupByCategory,
	pickPreviewPaths,
	totalSize,
} from '@/lib/selection-summary'
import { textSnippet } from '@/lib/text-item'
import { formatFileSize } from '@/lib/utils'
import { useSenderStore } from '@/store/sender-store'
import { useTranslation } from '../../i18n/react-i18next-compat'
import { Button } from '../ui/button'
import { Menu, MenuItem, MenuPopup, MenuTrigger } from '../ui/menu'
import { SelectionReviewDialog } from './SelectionReviewDialog'

interface SelectionSummaryProps {
	paths: string[]
	disabled: boolean
	onAddFiles: () => Promise<void>
	onAddFolders: () => Promise<void>
	onAddText: () => void
	onEditText: (path: string) => void
	onRemove: (paths: string[], name: string) => void
	onClear: () => void
	undo: { message: string; onUndo: () => void } | null
	onDismissUndo: () => void
}

const STACK_ROTATION = ['-rotate-8', '', 'rotate-8']
/** Largest selection whose groups start open in the review. */
const EXPANDED_LIMIT = 10

export function SelectionSummary({
	paths,
	disabled,
	onAddFiles,
	onAddFolders,
	onAddText,
	onEditText,
	onRemove,
	onClear,
	undo,
	onDismissUndo,
}: SelectionSummaryProps) {
	const { t } = useTranslation()
	const { mimeTypes, sizes } = useSelectionDetails(paths)
	const textItems = useSenderStore((state) => state.textItems)
	// The layout is chosen on opening and stays put while files are removed.
	const [review, setReview] = useState({
		open: false,
		grouped: false,
		expanded: false,
	})

	const addMoreRef = useRef<HTMLButtonElement>(null)

	const isSingle = paths.length === 1
	const firstName = getPathBaseName(paths[0] ?? '')
	// A lone text item reads as the message it is, not as its `.txt` file.
	const singleText = isSingle ? textItems[paths[0] ?? ''] : undefined
	const total = totalSize(paths, sizes)
	const sizeText =
		total === undefined
			? t('common:sender.calculatingSize')
			: total === null
				? t('common:sender.sizeUnavailable')
				: formatFileSize(total)
	const countText = t('common:sender.itemCount', { count: paths.length })
	const groups = groupByCategory(paths, mimeTypes)

	return (
		<div className="flex w-full min-w-0 flex-col items-center">
			{/* Quiet corner actions leave Start Sharing as the one solid button. */}
			<div className="flex w-full flex-wrap items-center justify-between gap-x-1">
				<Menu>
					<MenuTrigger
						disabled={disabled}
						render={
							<Button
								ref={addMoreRef}
								type="button"
								variant="ghost"
								size="sm"
								className="text-muted-foreground max-sm:px-1.5"
							/>
						}
					>
						<Plus />
						{t('common:sender.addMore')}
					</MenuTrigger>
					<MenuPopup align="start" side="bottom" sideOffset={6}>
						<MenuItem
							onClick={() => {
								void onAddFiles()
							}}
						>
							<FilePlus />
							{t('common:sender.addFile')}
						</MenuItem>
						<MenuItem
							onClick={() => {
								void onAddFolders()
							}}
						>
							<FolderPlus />
							{t('common:sender.addFolder')}
						</MenuItem>
						<MenuItem onClick={onAddText}>
							<Type />
							{t('common:sender.addText')}
						</MenuItem>
					</MenuPopup>
				</Menu>
				<Button
					type="button"
					variant="ghost"
					size="sm"
					className="ms-auto text-muted-foreground max-sm:px-1.5"
					disabled={disabled}
					onClick={onClear}
				>
					{t('common:sender.removeAll')}
				</Button>
			</div>

			<div className="flex w-full flex-1 flex-col items-center justify-center gap-3 max-sm:gap-2">
				<div
					aria-hidden="true"
					className="flex h-18 items-center justify-center max-sm:h-12"
				>
					{pickPreviewPaths(groups).map((path, index, shown) => (
						<div
							key={path}
							className={`flex w-16 shrink-0 items-center justify-center *:shrink-0 *:scale-125 max-sm:w-12 max-sm:*:scale-90 ${
								shown.length === 3 ? STACK_ROTATION[index] : ''
							}`}
						>
							<div>
								{getPreviewFileIcon(mimeTypes[path], getPathBaseName(path))}
							</div>
						</div>
					))}
				</div>

				<div className="w-full min-w-0">
					{singleText !== undefined ? (
						<>
							<p
								className="line-clamp-2 wrap-anywhere font-semibold text-base"
								dir="auto"
							>
								{textSnippet(singleText)}
							</p>
							<p className="text-muted-foreground text-sm tabular-nums">
								{t('common:sender.text.itemLabel')} · {sizeText}
							</p>
						</>
					) : isSingle ? (
						<>
							<p
								className="line-clamp-2 break-all font-semibold text-base"
								title={paths[0]}
							>
								{firstName}
							</p>
							<p className="text-muted-foreground text-sm tabular-nums">
								{sizeText}
							</p>
						</>
					) : (
						<>
							<p className="font-semibold text-xl tabular-nums">
								{countText} ·{' '}
								<span className="whitespace-nowrap">{sizeText}</span>
							</p>
							<p className="text-muted-foreground text-sm">
								{groups.map(([category, group], index) => (
									<Fragment key={category}>
										{index > 0 && ' · '}
										<span className="whitespace-nowrap">
											{t(`common:sender.categories.${category}`)} {group.length}
										</span>
									</Fragment>
								))}
							</p>
						</>
					)}
				</div>

				{singleText !== undefined && (
					<Button
						type="button"
						variant="link"
						size="sm"
						className="underline"
						disabled={disabled}
						onClick={() => onEditText(paths[0] ?? '')}
					>
						<Pencil />
						{t('common:sender.text.edit')}
					</Button>
				)}

				{!isSingle && (
					<Button
						type="button"
						variant="link"
						size="sm"
						className="underline"
						disabled={disabled}
						onClick={() => {
							onDismissUndo()
							setReview({
								open: true,
								grouped: groups.length > 1,
								expanded: paths.length <= EXPANDED_LIMIT,
							})
						}}
					>
						{t('common:sender.reviewFiles')}
						<ChevronRight className="rtl:-scale-x-100" />
					</Button>
				)}
			</div>

			<SelectionReviewDialog
				open={review.open}
				// One file has no Review files button to return to.
				finalFocus={isSingle ? addMoreRef : undefined}
				grouped={review.grouped}
				defaultExpanded={review.expanded}
				onOpenChange={(open) => {
					setReview((previous) => ({ ...previous, open }))
					if (!open) onDismissUndo()
				}}
				paths={paths}
				mimeTypes={mimeTypes}
				sizes={sizes}
				description={isSingle ? sizeText : `${countText} · ${sizeText}`}
				onRemove={onRemove}
				undo={undo}
			/>
		</div>
	)
}
