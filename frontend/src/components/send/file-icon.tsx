import { Folder, Pencil } from '@gravity-ui/icons'
import { Icon } from '@/components/ds/icon'
import { Tile } from '@/components/ds/tile'
import { FileTypeIcon } from '@/lib/fileIcons'

/** Lead for a file row: reUI File Type for files, a Tile for folders/messages. */
export function ItemLead({
	name,
	mimeType,
	kind,
}: {
	name?: string
	mimeType?: string
	kind: 'file' | 'folder' | 'message' | 'files'
}) {
	if (kind === 'folder') {
		return (
			<Tile>
				<Icon icon={Folder} />
			</Tile>
		)
	}
	if (kind === 'message') {
		return (
			<Tile>
				<Icon icon={Pencil} />
			</Tile>
		)
	}
	return (
		<span className="flex size-9 items-center justify-center">
			<FileTypeIcon
				fileName={name}
				mimeType={mimeType}
				size="default"
				variant="mono"
			/>
		</span>
	)
}
