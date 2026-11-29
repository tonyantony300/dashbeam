import { AnimatePresence, motion } from 'framer-motion'
import { ChevronDown, ChevronRight, Upload } from 'lucide-react'
import { useState } from 'react'
import { getPathBaseName } from '@/lib/selection-summary'
import { useTranslation } from '../../i18n/react-i18next-compat'
import type { DropzoneProps } from '../../types/sender'
import { SelectionSummary } from './SelectionSummary'
import { UndoNotice } from './UndoNotice'

export function Dropzone({
	isDragActive,
	selectedPaths,
	selectedPath,
	pathType,
	showFullPath,
	isLoading,
	onToggleFullPath,
	onAddFiles,
	onAddFolders,
	onRemoveSelectedPaths,
	onClearSelection,
	onRestoreSelectedPaths,
	onEmptyClick,
	dropzoneDragProps,
}: DropzoneProps) {
	const { t } = useTranslation()
	const hasSelection = selectedPaths.length > 0
	// The selection as it was before the last removal.
	const [removal, setRemoval] = useState<{
		paths: string[]
		message: string
	} | null>(null)
	const undo = removal
		? {
				message: removal.message,
				onUndo: () => {
					setRemoval(null)
					onRestoreSelectedPaths(removal.paths)
				},
			}
		: null

	/** `name` is what the undo message calls the removed files. */
	const removeWithUndo = (paths: string[], name: string) => {
		setRemoval({
			paths: selectedPaths,
			message: t('common:sender.removedItem', { name }),
		})
		onRemoveSelectedPaths(paths)
	}

	const clearWithUndo = () => {
		setRemoval({
			paths: selectedPaths,
			message: t('common:sender.selectionCleared'),
		})
		onClearSelection()
	}

	const getDropzoneStyles = () => {
		const baseStyles: React.CSSProperties = {}

		if (isDragActive) {
			return {
				...baseStyles,
				borderColor: 'var(--info)',
				backgroundColor: 'color-mix(in srgb, var(--info) 10%, transparent)',
			}
		}

		if (selectedPath && !isLoading) {
			return {
				...baseStyles,
			}
		}

		if (isLoading) {
			return {
				...baseStyles,
			}
		}

		return baseStyles
	}

	const getStatusText = () => {
		if (isLoading) return t('common:sender.preparingForTransport')
		if (isDragActive) return t('common:sender.dropFilesHere')
		if (selectedPaths.length > 1) return t('common:sender.itemSelected')
		if (selectedPath) {
			if (pathType === 'directory') return t('common:sender.folderSelected')
			if (pathType === 'file') return t('common:sender.fileSelected')
			return t('common:sender.itemSelected')
		}
		return t('common:sender.dragAndDrop')
	}

	const getSubText = () => {
		if (isLoading) return t('common:sender.pleaseWaitProcessing')
		if (selectedPaths.length > 1) {
			const firstPath = selectedPaths[0]
			const firstName = firstPath ? getPathBaseName(firstPath) : ''
			const extraCount = selectedPaths.length - 1
			return (
				<div>
					<div className="font-medium flex items-center justify-center">
						{t('common:sender.multipleItemsSelected', {
							count: extraCount,
							firstName:
								firstName.length > 40
									? `${firstName.slice(0, 40)}…`
									: firstName,
						})}
					</div>
				</div>
			)
		}
		if (selectedPath) {
			const fileName = getPathBaseName(selectedPath)
			const displayName =
				fileName.length > 60 ? `${fileName.slice(0, 60)}…` : fileName
			return (
				<div>
					<div
						className="font-medium cursor-pointer hover:opacity-80 transition-opacity flex items-center justify-center"
						onClick={onToggleFullPath}
						title="Click to toggle full path"
					>
						{displayName}
						<span className="-mr-2 hidden sm:block ">
							{showFullPath ? (
								<ChevronDown className="p-0.5 h-6 w-6" size={16} />
							) : (
								<ChevronRight className="p-0.5 h-6 w-6" size={16} />
							)}
						</span>
					</div>
					<div
						className="text-xs mt-1 opacity-75 break-all transition-opacity max-sm:hidden"
						style={{
							visibility: showFullPath ? 'visible' : 'hidden',
						}}
					>
						{selectedPath}
					</div>
				</div>
			)
		}
		return t('common:sender.orBrowse')
	}

	return (
		<>
			<motion.div
				layout
				transition={{ duration: 0.3, ease: 'easeInOut' }}
				style={getDropzoneStyles()}
				className={`relative border-2 border-dashed rounded-lg text-center transition-all duration-200 bg-accent text-accent-foreground h-fit min-h-64 shrink-0 border-border overflow-hidden ${hasSelection ? '' : 'cursor-pointer'}`}
				role={!hasSelection ? 'button' : undefined}
				tabIndex={!hasSelection && !isLoading ? 0 : undefined}
				aria-label={!hasSelection ? t('common:sender.orBrowse') : undefined}
				onClick={() => {
					if (hasSelection || isLoading || !onEmptyClick) return
					void onEmptyClick()
				}}
				onKeyDown={(event) => {
					if (hasSelection || isLoading || !onEmptyClick) return
					if (event.key === 'Enter' || event.key === ' ') {
						event.preventDefault()
						void onEmptyClick()
					}
				}}
				{...dropzoneDragProps}
			>
				<motion.div
					key={selectedPath ? 'selected' : 'empty'}
					initial={{ opacity: 0, filter: 'blur(4px)' }}
					animate={{ opacity: 1, filter: 'blur(0px)' }}
					exit={{ opacity: 0, filter: 'blur(4px)' }}
					transition={{ duration: 0.25 }}
					className={`h-full w-full sm:p-5 ${hasSelection ? 'p-2' : 'p-4'}`}
				>
					{!hasSelection && (
						<div className="flex h-full min-h-52 w-full flex-col items-center justify-center space-y-4">
							<div className="flex justify-center items-center h-16">
								<Upload
									className="h-12 w-12 text-foreground/60 data-active:text-accent-foreground transition-transform"
									data-active={isDragActive ? 'true' : 'false'}
								/>
							</div>

							<div>
								<p className=" hidden sm:block text-lg font-medium mb-2 text-accent-foreground">
									{getStatusText()}
								</p>
								<div className="text-sm truncate text-muted-foreground">
									{getSubText()}
								</div>
							</div>
						</div>
					)}

					<AnimatePresence initial={false}>
						{hasSelection && (
							<motion.div
								key="selection-summary"
								initial={{ opacity: 0, y: 10 }}
								animate={{ opacity: 1, y: 0 }}
								exit={{ opacity: 0, y: 6 }}
								transition={{ duration: 0.2 }}
								className="flex min-h-52 w-full max-sm:min-h-59"
							>
								<SelectionSummary
									paths={selectedPaths}
									disabled={isLoading}
									onAddFiles={onAddFiles}
									onAddFolders={onAddFolders}
									onRemove={removeWithUndo}
									onClear={clearWithUndo}
									undo={undo}
									onDismissUndo={() => setRemoval(null)}
								/>
							</motion.div>
						)}
					</AnimatePresence>
				</motion.div>
			</motion.div>
			{/* Outside the dropzone, which is itself a button while empty. */}
			{!hasSelection && undo && <UndoNotice {...undo} focusOnMount />}
		</>
	)
}
