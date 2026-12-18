import type { ReactElement } from 'react'
import { FileType, getFileType } from '@/components/reui/file-type'

type FileIconSize = 'mini' | 'xs' | 'sm' | 'default' | 'lg' | 'xl'

const FOLDER_MIME_TYPES = new Set([
	'application/x-iroh-collection',
	'inode/directory',
])

/**
 * Resolves a file to the reUI File Type `type`. The extension wins over the
 * MIME type, since transfer metadata often reports a generic MIME
 * (application/octet-stream) for files that have a precise extension.
 */
export function resolveFileType(mimeType?: string, fileName?: string): string {
	if (mimeType && FOLDER_MIME_TYPES.has(mimeType)) return 'folder'
	if (fileName) {
		const fromName = getFileType(fileName)
		if (fromName !== 'empty') return fromName
	}
	if (mimeType && mimeType !== 'application/octet-stream') {
		return getFileType(mimeType)
	}
	return 'empty'
}

/** The one file icon in the app: reUI's File Type. */
export function FileTypeIcon({
	mimeType,
	fileName,
	isFolder,
	size = 'sm',
	variant,
	className,
}: {
	mimeType?: string
	fileName?: string
	isFolder?: boolean
	size?: FileIconSize
	variant?: 'outline' | 'solid' | 'light' | 'mono'
	className?: string
}) {
	return (
		<FileType
			type={isFolder ? 'folder' : resolveFileType(mimeType, fileName)}
			size={size}
			variant={variant}
			className={className}
		/>
	)
}

export function getPreviewFileIcon(
	mimeType?: string,
	fileName?: string
): ReactElement {
	return <FileTypeIcon mimeType={mimeType} fileName={fileName} />
}
