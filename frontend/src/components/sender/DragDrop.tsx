import { useEffect } from 'react'
import { Dropzone } from './Dropzone'
import { BrowseButtons } from './BrowseButtons'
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
				/>
			)}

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
