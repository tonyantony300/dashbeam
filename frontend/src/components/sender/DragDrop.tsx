import { useEffect, useState } from 'react'
import { replaceTextItem, stageTextItem } from '@/lib/text-item-actions'
import { useSenderStore } from '@/store/sender-store'
import { Dropzone } from './Dropzone'
import { BrowseButtons } from './BrowseButtons'
import { ComposeTextDialog } from './ComposeTextDialog'
import { AppAlertDialog } from '../AppAlertDialog'
import { FileCopyProgressDialog } from '../common/FileCopyProgressDialog'
import { useDragDrop } from '../../hooks/useDragDrop'

interface DragDropProps {
	onFileSelect: (path: string, pathType?: 'file' | 'directory') => Promise<void>
	onFilesSelect: (
		paths: string[],
		pathType?: 'file' | 'directory'
	) => Promise<void>
	onRemoveSelectedPaths: (paths: string[]) => void
	onRestoreSelectedPaths: (paths: string[]) => void
	selectedPaths: string[]
	selectedPath?: string | null
	isLoading?: boolean
	onClearSelection: () => void
}

export function DragDrop({
	onFileSelect,
	onFilesSelect,
	onRemoveSelectedPaths,
	onRestoreSelectedPaths,
	selectedPaths,
	selectedPath,
	isLoading,
	onClearSelection,
}: DragDropProps) {
	const {
		isDragActive,
		pathType,
		showFullPath,
		alertDialog,
		isCopying,
		copyProgress,
		copyFileName,
		copyTotalBytes,
		cancelCopy,
		toggleFullPath,
		browseFile,
		addMoreFiles,
		addMoreFolders,
		browseFolder,
		closeAlert,
		checkPathType,
		dropzoneDragProps,
	} = useDragDrop(onFileSelect, onFilesSelect)

	useEffect(() => {
		if (selectedPath) {
			checkPathType(selectedPath)
		}
	}, [selectedPath, checkPathType])

	// `editPath` is the text item being edited, or null for a new one. It is
	// kept after closing so the dialog doesn't change title while fading out.
	const [composer, setComposer] = useState<{
		open: boolean
		editPath: string | null
	}>({ open: false, editPath: null })
	const editedText = useSenderStore((state) =>
		composer.editPath ? state.textItems[composer.editPath] : undefined
	)

	const submitText = async (text: string) => {
		if (composer.editPath) {
			await replaceTextItem(composer.editPath, text)
			return
		}
		const path = await stageTextItem(text)
		await onFilesSelect([path], 'file')
	}

	// Full height with a selection would push Start Sharing off a phone screen.
	return (
		<div
			className={`flex flex-col justify-between ${selectedPath ? '' : 'h-full'}`}
		>
			<Dropzone
				isDragActive={isDragActive}
				selectedPaths={selectedPaths}
				selectedPath={selectedPath || null}
				pathType={pathType}
				showFullPath={showFullPath}
				isLoading={isLoading || false}
				onToggleFullPath={toggleFullPath}
				onAddFiles={addMoreFiles}
				onAddFolders={addMoreFolders}
				onAddText={() => setComposer({ open: true, editPath: null })}
				onEditText={(path) => setComposer({ open: true, editPath: path })}
				onRemoveSelectedPaths={onRemoveSelectedPaths}
				onClearSelection={onClearSelection}
				onEmptyClick={browseFile}
				onRestoreSelectedPaths={onRestoreSelectedPaths}
				dropzoneDragProps={dropzoneDragProps}
			/>

			{!selectedPath && (
				<BrowseButtons
					isLoading={isLoading || false}
					onBrowseFile={browseFile}
					onBrowseFolder={browseFolder}
					onComposeText={() => setComposer({ open: true, editPath: null })}
				/>
			)}

			<ComposeTextDialog
				open={composer.open}
				onOpenChange={(open) =>
					setComposer((previous) => ({ ...previous, open }))
				}
				initialText={editedText}
				onSubmit={submitText}
			/>

			<AppAlertDialog
				isOpen={alertDialog.isOpen}
				title={alertDialog.title}
				description={alertDialog.description}
				type={alertDialog.type}
				onClose={closeAlert}
			/>

			<FileCopyProgressDialog
				open={isCopying}
				fileName={copyFileName}
				progress={copyProgress}
				totalBytes={copyTotalBytes}
				onCancel={cancelCopy}
			/>
		</div>
	)
}
