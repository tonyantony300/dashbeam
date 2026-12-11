import { ChevronRight } from 'lucide-react'
import {
	type ChangeEvent,
	type RefObject,
	useCallback,
	useEffect,
	useMemo,
	useRef,
	useState,
} from 'react'
import {
	type FileCategory,
	filterAndSortPaths,
	getPathBaseName,
	groupByCategory,
	type PathSizes,
	type SelectionSort,
	takeRows,
	totalSize,
} from '@/lib/selection-summary'
import { replaceTextItem } from '@/lib/text-item-actions'
import { formatFileSize } from '@/lib/utils'
import { useSenderStore } from '@/store/sender-store'
import { useTranslation } from '../../i18n/react-i18next-compat'
import { Button } from '../ui/button'
import {
	Collapsible,
	CollapsiblePanel,
	CollapsibleTrigger,
} from '../ui/collapsible'
import {
	Dialog,
	DialogClose,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogPopup,
	DialogTitle,
} from '../ui/dialog'
import { Input } from '../ui/input'
import {
	Select,
	SelectItem,
	SelectPopup,
	SelectTrigger,
	SelectValue,
} from '../ui/select'
import { ComposeTextDialog } from './ComposeTextDialog'
import { SelectionFileRow } from './SelectionFileRow'
import { UndoNotice } from './UndoNotice'

/** Rows drawn at first, and added each time the list is scrolled to its end. */
const ROW_STEP = 100

interface ReviewBodyProps {
	/** Show one collapsible group per file type instead of a flat list. */
	grouped: boolean
	defaultExpanded: boolean
	paths: string[]
	mimeTypes: Record<string, string>
	sizes: PathSizes
	description: string
	onRemove: (paths: string[], name: string) => void
	undo: { message: string; onUndo: () => void } | null
}

interface SelectionReviewDialogProps extends ReviewBodyProps {
	open: boolean
	onOpenChange: (open: boolean) => void
	/** Set when the control that opened the dialog is gone. */
	finalFocus?: RefObject<HTMLButtonElement | null>
}

export function SelectionReviewDialog({
	open,
	onOpenChange,
	finalFocus,
	...body
}: SelectionReviewDialogProps) {
	// Kept here so that the choice outlives the popup.
	const [sort, setSort] = useState<SelectionSort>('added')

	return (
		<Dialog open={open} onOpenChange={onOpenChange}>
			<DialogPopup
				finalFocus={finalFocus}
				className="h-[min(36rem,calc(100dvh-2rem))] max-sm:h-[calc(100dvh-3rem)]"
			>
				{/* Lives only while the popup does, so it keeps its rows as it closes. */}
				<ReviewBody {...body} sort={sort} onSortChange={setSort} />
			</DialogPopup>
		</Dialog>
	)
}

function ReviewBody({
	grouped,
	defaultExpanded,
	paths,
	mimeTypes,
	sizes,
	description,
	onRemove,
	undo,
	sort,
	onSortChange,
}: ReviewBodyProps & {
	sort: SelectionSort
	onSortChange: (sort: SelectionSort) => void
}) {
	const { t } = useTranslation()
	const [query, setQuery] = useState('')
	const [toggled, setToggled] = useState<
		Partial<Record<FileCategory, boolean>>
	>({})
	const [limit, setLimit] = useState(ROW_STEP)
	const listRef = useRef<HTMLDivElement>(null)
	const sentinelRef = useRef<HTMLDivElement>(null)
	const pendingFocusRef = useRef<{ selector: string; index: number } | null>(
		null
	)
	const textItems = useSenderStore((state) => state.textItems)
	// The text row being edited. Kept after closing so the composer keeps its
	// content while it fades out.
	const [composer, setComposer] = useState<{
		open: boolean
		path: string | null
	}>({ open: false, path: null })
	const handleEditText = useCallback(
		(path: string) => setComposer({ open: true, path }),
		[]
	)

	// The focused button disappears with what it removed, so focus its neighbour.
	useEffect(() => {
		const pending = pendingFocusRef.current
		if (!pending || !paths.length) return
		pendingFocusRef.current = null
		const list = listRef.current
		const targets = list?.querySelectorAll<HTMLElement>(pending.selector)
		const target = targets?.length
			? targets[Math.min(pending.index, targets.length - 1)]
			: list?.querySelector('button')
		target?.focus()
	}, [paths])

	const removeFile = (path: string, button: HTMLElement) => {
		const selector = '[data-remove-file]'
		const buttons = listRef.current?.querySelectorAll(selector)
		pendingFocusRef.current = {
			selector,
			index: Array.from(buttons ?? []).indexOf(button),
		}
		onRemove(
			[path],
			path in textItems
				? t('common:sender.text.itemLabel')
				: getPathBaseName(path)
		)
	}
	const removeFileRef = useRef(removeFile)
	removeFileRef.current = removeFile
	const handleRemoveFile = useCallback(
		(path: string, button: HTMLElement) => removeFileRef.current(path, button),
		[]
	)

	// A new search or order starts again from the top with the first rows.
	const restartList = () => {
		setLimit(ROW_STEP)
		listRef.current?.scrollTo({ top: 0 })
	}

	const isSearching = query.trim() !== ''
	const visiblePaths = useMemo(
		() => filterAndSortPaths(paths, sizes, query, sort),
		[paths, sizes, query, sort]
	)
	const groups = grouped ? groupByCategory(visiblePaths, mimeTypes) : []
	// Searching shows every match, so groups cannot be closed.
	const isGroupOpen = (category: FileCategory) =>
		isSearching || (toggled[category] ?? defaultExpanded)
	// Only the first rows are drawn. Closed groups draw none, so they use none.
	const { shown, hasMore } = takeRows(
		grouped
			? groups.map(([category, group]) => (isGroupOpen(category) ? group : []))
			: [visiblePaths],
		limit
	)

	// Draw more rows each time the end of the list scrolls into view. One
	// observer for the whole list: a group that is still opening keeps the end
	// in view, and observing again would add rows for as long as it animates.
	useEffect(() => {
		const sentinel = sentinelRef.current
		if (!hasMore || !sentinel) return
		const observer = new IntersectionObserver(
			(entries) => {
				if (entries.some((entry) => entry.isIntersecting)) {
					setLimit((current) => current + ROW_STEP)
				}
			},
			{ root: listRef.current, rootMargin: '400px' }
		)
		observer.observe(sentinel)
		return () => observer.disconnect()
	}, [hasMore])

	const sortOptions: { value: SelectionSort; label: string }[] = [
		{ value: 'added', label: t('common:sender.sortAdded') },
		{ value: 'name', label: t('common:sender.sortName') },
		{ value: 'size', label: t('common:sender.sortSize') },
	]

	const renderRows = (rows: string[]) => (
		<ul>
			{rows.map((path) => (
				<SelectionFileRow
					key={path}
					path={path}
					mimeType={mimeTypes[path]}
					size={sizes[path]}
					text={textItems[path]}
					onRemove={handleRemoveFile}
					onEdit={handleEditText}
				/>
			))}
		</ul>
	)

	return (
		<>
			<DialogHeader>
				<DialogTitle>{t('common:sender.reviewFiles')}</DialogTitle>
				<DialogDescription>{description}</DialogDescription>
			</DialogHeader>

			<div className="flex flex-col gap-2 px-6 pb-3 sm:flex-row">
				<Input
					type="search"
					value={query}
					onChange={(event: ChangeEvent<HTMLInputElement>) => {
						setQuery(event.currentTarget.value)
						restartList()
					}}
					placeholder={t('common:sender.searchFiles')}
					aria-label={t('common:sender.searchFiles')}
				/>
				<Select
					items={sortOptions}
					value={sort}
					onValueChange={(value) => {
						onSortChange(value as SelectionSort)
						restartList()
					}}
				>
					<SelectTrigger
						className="sm:w-44 sm:shrink-0"
						aria-label={t('common:sender.sortLabel')}
					>
						<SelectValue />
					</SelectTrigger>
					<SelectPopup>
						{sortOptions.map((option) => (
							<SelectItem key={option.value} value={option.value}>
								{option.label}
							</SelectItem>
						))}
					</SelectPopup>
				</Select>
			</div>

			<div
				ref={listRef}
				className="min-h-0 flex-1 overflow-y-auto overscroll-contain border-t px-4 py-2"
			>
				{!visiblePaths.length ? (
					<p
						role="status"
						className="py-4 text-center text-muted-foreground text-sm"
					>
						{t('common:sender.noMatches')}
					</p>
				) : !grouped ? (
					renderRows(shown[0] ?? [])
				) : (
					groups.map(([category, group], index) => {
						const label = t(`common:sender.categories.${category}`)
						const size = totalSize(group, sizes)
						return (
							<Collapsible
								key={category}
								open={isGroupOpen(category)}
								disabled={isSearching}
								onOpenChange={(next) =>
									setToggled((previous) => ({
										...previous,
										[category]: next,
									}))
								}
								className="border-b last:border-b-0"
							>
								<div className="flex items-center gap-2 py-1">
									<h3 className="min-w-0 flex-1">
										<CollapsibleTrigger
											data-group-trigger=""
											className="group/trigger flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-start outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring disabled:cursor-default disabled:hover:bg-transparent"
										>
											<ChevronRight
												aria-hidden="true"
												className="size-4 shrink-0 text-muted-foreground transition-transform group-data-panel-open/trigger:rotate-90 motion-reduce:transition-none rtl:-scale-x-100"
											/>
											<span className="min-w-0">
												<span className="block truncate font-medium text-sm">
													{label} · {group.length}
												</span>
												<span className="block text-muted-foreground text-xs tabular-nums">
													{typeof size === 'number'
														? formatFileSize(size)
														: size === undefined
															? '…'
															: '-'}
												</span>
											</span>
										</CollapsibleTrigger>
									</h3>
									{/* Hidden while searching: "all" would be ambiguous. */}
									{!isSearching && (
										<Button
											type="button"
											variant="ghost"
											size="sm"
											className="text-muted-foreground"
											aria-label={`${t('common:sender.removeAll')}: ${label}`}
											onClick={() => {
												pendingFocusRef.current = {
													selector: '[data-group-trigger]',
													index,
												}
												onRemove(group, label)
											}}
										>
											{t('common:sender.removeAll')}
										</Button>
									)}
								</div>
								<CollapsiblePanel className="motion-reduce:transition-none">
									{renderRows(shown[index] ?? [])}
								</CollapsiblePanel>
							</Collapsible>
						)
					})
				)}
				{hasMore && (
					<div ref={sentinelRef} aria-hidden="true" className="h-px" />
				)}
			</div>

			<DialogFooter className="items-center max-sm:flex-col pb-[calc(--spacing(4)+env(safe-area-inset-bottom))] sm:justify-between">
				<div className="min-w-0 max-sm:w-full">
					{undo && (
						<UndoNotice
							message={undo.message}
							onUndo={() => {
								pendingFocusRef.current = { selector: 'button', index: 0 }
								undo.onUndo()
							}}
						/>
					)}
				</div>
				<DialogClose render={<Button className="max-sm:w-full" />}>
					{t('common:transfer.done')}
				</DialogClose>
			</DialogFooter>

			{/* Rendered inside this popup so it opens as a nested dialog. */}
			<ComposeTextDialog
				open={composer.open}
				onOpenChange={(open) =>
					setComposer((previous) => ({ ...previous, open }))
				}
				initialText={composer.path ? textItems[composer.path] : undefined}
				onSubmit={async (text) => {
					if (composer.path) await replaceTextItem(composer.path, text)
				}}
			/>
		</>
	)
}
