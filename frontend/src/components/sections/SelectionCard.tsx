import {
	FileArchiveIcon,
	FileIcon,
	FilePdfIcon,
	FileTextIcon,
	FolderSimpleIcon,
	ImageIcon,
	MusicNoteIcon,
	VideoIcon,
} from '@phosphor-icons/react'
import { Button } from '@/components/ui/button'
import { useTranslation } from '@/i18n'

// Neutral type tiles: the icon tells the file type apart, not a colour.
const types = [
	{
		test: /^(jpe?g|png|gif|webp|heic|heif|svg|avif)$/,
		Icon: ImageIcon,
	},
	{
		test: /^(mp4|mov|mkv|avi|webm|m4v)$/,
		Icon: VideoIcon,
	},
	{
		test: /^(mp3|wav|flac|m4a|aac|ogg)$/,
		Icon: MusicNoteIcon,
	},
	{
		test: /^pdf$/,
		Icon: FilePdfIcon,
	},
	{
		test: /^(zip|rar|7z|gz|tar)$/,
		Icon: FileArchiveIcon,
	},
	{
		test: /^(docx?|txt|md|rtf|pages|xlsx?|csv|pptx?|key)$/,
		Icon: FileTextIcon,
	},
]
function TypeTile({ name, folder }: { name: string; folder?: boolean }) {
	const ext = name.split('.').pop()?.toLowerCase() ?? ''
	const Icon = folder
		? FolderSimpleIcon
		: (types.find((x) => x.test.test(ext))?.Icon ?? FileIcon)
	return (
		<span className="grid size-10 shrink-0 place-items-center rounded-xl bg-muted text-foreground">
			<Icon weight="fill" className="size-5" />
		</span>
	)
}

export interface Item {
	name: string
	size: string
	kind: 'file' | 'folder' | 'image' | 'video'
	detail?: string
}

/** What is being sent or received: count, total, and the first few items. */
export function SelectionCard({
	title,
	total,
	items,
	from,
	editable,
}: {
	title: string
	total: string
	items: Item[]
	from?: string
	editable?: boolean
}) {
	const { t } = useTranslation()
	const shown = items.slice(0, 3)
	return (
		<section className="rounded-2xl border bg-card text-card-foreground">
			<header className="flex items-center gap-3 px-3 py-3">
				<div className="min-w-0 flex-1">
					<div className="truncate font-medium text-sm">{title}</div>
					{from && (
						<div className="truncate text-muted-foreground text-xs">
							{t('common:selection.from', { name: from })}
						</div>
					)}
				</div>
				<span className="shrink-0 text-muted-foreground text-xs tabular-nums">
					{total}
				</span>
				{editable && (
					<Button size="sm" variant="secondary">
						{t('common:selection.edit')}
					</Button>
				)}
			</header>
			<ul className="divide-y border-t">
				{shown.map(({ name, size, kind, detail }) => (
					<li
						key={name}
						className="flex min-h-14 items-center gap-3 px-3 py-2 text-sm"
					>
						<TypeTile name={name} folder={kind === 'folder'} />
						<span className="min-w-0 flex-1 truncate">{name}</span>
						<span className="shrink-0 text-muted-foreground text-xs tabular-nums">
							{detail ? `${detail} · ` : ''}
							{size}
						</span>
					</li>
				))}
				{items.length > shown.length && (
					<li className="px-3 py-2.5 text-muted-foreground text-xs">
						{t('common:selection.more', { count: items.length - shown.length })}
					</li>
				)}
			</ul>
		</section>
	)
}
