import { ArrowUpFromSquare, File, Folder, Pencil } from '@gravity-ui/icons'
import type { DropzoneDragProps } from '@/types/sender'
import { Button } from '@/components/ds/button'
import { Icon } from '@/components/ds/icon'
import { useTranslation } from '@/i18n'
import { cn } from '@/lib/utils'

/** Dashed drop bar with Files / Folder / Text (kept apart from the staged items). */
export function AddTray({
	isDragActive,
	disabled,
	onFiles,
	onFolder,
	onText,
	dragProps,
}: {
	isDragActive: boolean
	disabled?: boolean
	onFiles: () => void
	onFolder: () => void
	onText: () => void
	dragProps?: DropzoneDragProps
}) {
	const { t } = useTranslation()
	const buttons = (
		<>
			<Button
				tone="secondary"
				size="sm"
				disabled={disabled}
				onClick={onFiles}
				icon={<Icon icon={File} size="sm" />}
			>
				{t('common:sendPage.files')}
			</Button>
			<Button
				tone="secondary"
				size="sm"
				disabled={disabled}
				onClick={onFolder}
				icon={<Icon icon={Folder} size="sm" />}
			>
				{t('common:sendPage.folder')}
			</Button>
			<Button
				tone="secondary"
				size="sm"
				disabled={disabled}
				onClick={onText}
				icon={<Icon icon={Pencil} size="sm" />}
			>
				{t('common:sendPage.text')}
			</Button>
		</>
	)
	return (
		<div
			{...dragProps}
			className={cn(
				'flex items-center gap-2.5 rounded-lg border-[1.5px] border-line-strong border-dashed p-2 transition-colors duration-150 hover:border-foreground-tertiary sm:py-2.5 sm:pr-2.5 sm:pl-4',
				isDragActive && 'border-info bg-info-soft/40',
				disabled && 'pointer-events-none opacity-60'
			)}
		>
			<Icon
				icon={ArrowUpFromSquare}
				className="hidden text-foreground-secondary sm:block"
			/>
			<span className="hidden flex-1 text-desc text-foreground-secondary sm:block">
				{isDragActive
					? t('common:sendPage.dropNow')
					: t('common:sendPage.dropHint')}
			</span>
			<div className="flex flex-1 gap-2 sm:flex-none max-sm:[&>button]:h-9 max-sm:[&>button]:flex-1">
				{buttons}
			</div>
		</div>
	)
}
